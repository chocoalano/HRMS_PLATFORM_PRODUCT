//! Cycles: what HR writes about one, and moving it one step forward.

use laravel::db;
use serde_json::json;

use super::calibrate_results;
use super::manage_participants;
use super::manage_participants::OWN_LINK;
use super::publish_results;
use super::run_reviews;
use crate::domains::performance::application::commands::Creating;
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::{CompetencyRepository, CycleRepository};
use crate::domains::performance::domain::{
    AuditAction, AuditEntry, CYCLE_ADVANCED, CYCLE_CREATED, Cycle, CycleDetails, CycleRefusal, CycleStatus, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CycleRefusal>>;

pub async fn list(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Cycle>> {
    ports.cycles().list(scope).await
}

pub async fn find(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Option<Cycle>> {
    ports.cycles().find(scope, id).await
}

fn trimmed(mut details: CycleDetails) -> CycleDetails {
    details.name = details.name.split_whitespace().collect::<Vec<_>>().join(" ");
    for label in &mut details.settings.scale_labels {
        *label = label.trim().to_owned();
    }

    details
}

async fn name_taken(ports: &impl Ports, scope: TenantScope, name: &str, except: Option<u64>) -> laravel::Result<bool> {
    let name = name.to_lowercase();

    Ok(ports
        .cycles()
        .list(scope)
        .await?
        .iter()
        .any(|one| Some(one.id) != except && one.details.name.to_lowercase() == name))
}

/// A new draft. The same form sent twice makes one.
pub async fn create(ports: &impl Ports, tenant: &Tenant, user: &User, asked: Creating) -> Done<Cycle> {
    let scope = TenantScope::of(tenant);
    let details = trimmed(asked.details);
    if let Err(refusal) = policies::validate_cycle(&details) {
        return Ok(Err(refusal));
    }

    let made = db::transaction(async |_| {
        if let Some(key) = &asked.client_key
            && let Some(made) = ports.cycles().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok(made));
        }
        if name_taken(ports, scope, &details.name, None).await? {
            return Ok(Err(CycleRefusal::NameTaken));
        }
        let cycle = ports
            .cycles()
            .add(scope, &details, &user.sub, asked.client_key.as_deref())
            .await?;
        let subject = format!("performance_cycle:{}", cycle.id);
        let meta = json!({ "cycle_id": cycle.id });
        let entry = AuditEntry {
            action: AuditAction::CycleCreated,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), CYCLE_CREATED, &subject, meta)
            .await?;

        Ok::<_, laravel::Error>(Ok(cycle))
    })
    .await;

    match made {
        // The same name, or the same form, at the same moment.
        Err(error) if db::is_unique_violation(&error) => {
            let by_key = match &asked.client_key {
                Some(key) => ports.cycles().by_client_key(scope, &user.sub, key).await?,
                None => None,
            };
            Ok(by_key.ok_or(CycleRefusal::NameTaken))
        }
        other => other,
    }
}

/// A draft is rewritten whole. Once it has opened, only its name, last day and cadence change.
pub async fn update(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, details: CycleDetails) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let details = trimmed(details);
    if let Err(refusal) = policies::validate_cycle(&details) {
        return Ok(Err(refusal));
    }

    let saved = db::transaction(async |_| {
        ports.cycles().lock(scope, id).await?;
        let Some(cycle) = ports.cycles().find(scope, id).await? else {
            return Ok(Err(CycleRefusal::Unknown));
        };
        if cycle.details == details {
            return Ok(Ok(()));
        }
        if matches!(cycle.status, CycleStatus::Published | CycleStatus::Closed) {
            return Ok(Err(CycleRefusal::Frozen));
        }
        if cycle.status != CycleStatus::Draft {
            let mut allowed = cycle.details.clone();
            allowed.name.clone_from(&details.name);
            allowed.ends_on = details.ends_on;
            allowed.cadence = details.cadence;
            if allowed != details {
                return Ok(Err(CycleRefusal::Frozen));
            }
        }
        if name_taken(ports, scope, &details.name, Some(id)).await? {
            return Ok(Err(CycleRefusal::NameTaken));
        }
        ports.cycles().update(scope, id, &details).await?;
        let entry = AuditEntry {
            action: AuditAction::CycleUpdated,
            subject: format!("performance_cycle:{id}"),
            meta: json!({ "cycle_id": id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await;

    match saved {
        Err(error) if db::is_unique_violation(&error) => Ok(Err(CycleRefusal::NameTaken)),
        other => other,
    }
}

/// Throws away a cycle that never opened.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, id).await?;
        let Some(cycle) = ports.cycles().find(scope, id).await? else {
            return Ok(Err(CycleRefusal::Unknown));
        };
        if cycle.status != CycleStatus::Draft {
            return Ok(Err(CycleRefusal::Frozen));
        }
        ports.cycles().remove(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::CycleRemoved,
            subject: format!("performance_cycle:{id}"),
            meta: json!({ "cycle_id": id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Copies the chosen competencies from the library again, so that opening fixes what it holds now.
async fn freeze_competencies(ports: &impl Ports, scope: TenantScope, cycle_id: u64) -> laravel::Result<()> {
    let library = ports.competencies().all(scope).await?;
    let mut chosen = ports.cycles().competencies(scope, cycle_id).await?;
    for one in &mut chosen {
        if let Some(now) = library.iter().find(|entry| entry.id == one.competency_id) {
            one.name.clone_from(&now.details.name);
            one.description.clone_from(&now.details.description);
            one.levels.clone_from(&now.details.levels);
        }
    }

    ports.cycles().replace_competencies(scope, cycle_id, &chosen).await
}

/// Tells everyone taking part that their goals are asked for.
async fn announce(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let people = manage_participants::people(ports, scope).await?;
    for one in ports.cycles().participants(scope, cycle.id).await? {
        let Some(account) = people
            .get(&one.employee_id)
            .filter(|person| person.here())
            .and_then(|person| person.user_id)
        else {
            continue;
        };
        let key = format!("performance:opened:{}:{}", cycle.id, one.employee_id);
        let title = format!("Siklus {} dibuka. Susun target Anda.", cycle.details.name);
        let link = format!("{OWN_LINK}?cycle={}", cycle.id);
        ports.team().notify(tenant, account, &key, &title, Some(&link)).await?;
    }

    Ok(())
}

/// Moves the cycle to `to`, which must be the next step. Asking for the step it is at changes
/// nothing, so that a double click moves it once.
pub async fn advance(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, to: CycleStatus) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, id).await?;
        let Some(mut cycle) = ports.cycles().find(scope, id).await? else {
            return Ok(Err(CycleRefusal::Unknown));
        };
        if cycle.status == to {
            return Ok(Ok(()));
        }
        let from = cycle.status;
        if let Err(refusal) = policies::next_status(from, to) {
            return Ok(Err(refusal));
        }
        if from == CycleStatus::Draft {
            if ports.cycles().participants(scope, id).await?.is_empty() {
                manage_participants::fill(ports, tenant, user, &cycle).await?;
                if ports.cycles().participants(scope, id).await?.is_empty() {
                    return Ok(Err(CycleRefusal::NoParticipants));
                }
            }
            freeze_competencies(ports, scope, id).await?;
        }
        if to == CycleStatus::Review
            && let Err(refusal) = run_reviews::open(ports, tenant, user, &cycle).await?
        {
            return Ok(Err(refusal));
        }
        if !ports.cycles().transition(scope, id, from, to, tenancy::today()).await? {
            return Ok(Err(CycleRefusal::BadStatus));
        }
        cycle.status = to;
        if from == CycleStatus::Review {
            run_reviews::close(ports, tenant, user, &cycle).await?;
            Box::pin(calibrate_results::snapshot(ports, tenant, &cycle)).await?;
            calibrate_results::announce(ports, tenant, &cycle).await?;
        }
        if to == CycleStatus::Published {
            Box::pin(publish_results::publish(ports, tenant, user, &cycle)).await?;
        }
        if to == CycleStatus::GoalSetting {
            // Managers may have changed since people were added.
            manage_participants::current(ports, tenant, &cycle).await?;
            announce(ports, tenant, &cycle).await?;
        }
        let subject = format!("performance_cycle:{id}");
        let meta = json!({ "cycle_id": id, "from": from, "to": to });
        let entry = AuditEntry {
            action: AuditAction::CycleAdvanced,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), CYCLE_ADVANCED, &subject, meta)
            .await?;

        Ok(Ok(()))
    })
    .await
}
