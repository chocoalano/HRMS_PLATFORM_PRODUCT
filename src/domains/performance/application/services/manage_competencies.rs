//! The competency library, and which of it a cycle reviews people on.

use laravel::db;
use serde_json::json;

use crate::domains::performance::application::ports::{Journal, Ports};
use crate::domains::performance::domain::repositories::{CompetencyRepository, CycleRepository};
use crate::domains::performance::domain::{
    AuditAction, AuditEntry, Competency, CompetencyChoice, CompetencyDetails, CompetencyRefusal, CompetencyTarget,
    CycleCompetency, CycleStatus, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CompetencyRefusal>>;

pub async fn library(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Competency>> {
    ports.competencies().all(scope).await
}

pub async fn of_cycle(ports: &impl Ports, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<CycleCompetency>> {
    ports.cycles().competencies(scope, cycle_id).await
}

fn trimmed(mut details: CompetencyDetails) -> CompetencyDetails {
    details.name = details.name.split_whitespace().collect::<Vec<_>>().join(" ");
    details.description = details.description.trim().to_owned();
    for level in &mut details.levels {
        *level = level.trim().to_owned();
    }

    details
}

/// Writes a new competency, or rewrites one. Cycles keep the copy they took.
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    id: Option<u64>,
    details: CompetencyDetails,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let details = trimmed(details);
    if let Err(refusal) = policies::validate_competency(&details) {
        return Ok(Err(refusal));
    }

    let saved = db::transaction(async |_| {
        let library = ports.competencies().all(scope).await?;
        let name = details.name.to_lowercase();
        let namesake = library
            .iter()
            .find(|one| !one.archived && Some(one.id) != id && one.details.name.to_lowercase() == name);
        if let Some(namesake) = namesake {
            // The same form sent twice.
            return Ok(if id.is_none() && namesake.details == details {
                Ok(())
            } else {
                Err(CompetencyRefusal::NameTaken)
            });
        }
        let saved = match id {
            Some(id) => {
                let Some(found) = library.iter().find(|one| one.id == id && !one.archived) else {
                    return Ok(Err(CompetencyRefusal::Unknown));
                };
                if found.details == details {
                    return Ok(Ok(()));
                }
                ports.competencies().update(scope, id, &details).await?;
                id
            }
            None => ports.competencies().add(scope, &details, &user.sub).await?,
        };
        let entry = AuditEntry {
            action: AuditAction::CompetencySaved,
            subject: format!("performance_competency:{saved}"),
            meta: json!({ "competency_id": saved }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok::<_, laravel::Error>(Ok(()))
    })
    .await;

    match saved {
        Err(error) if db::is_unique_violation(&error) => Ok(Err(CompetencyRefusal::NameTaken)),
        other => other,
    }
}

/// Takes a competency out of the library. Cycles that hold it keep their copy.
pub async fn archive(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !ports
            .competencies()
            .find(scope, id)
            .await?
            .is_some_and(|one| !one.archived)
        {
            return Ok(Err(CompetencyRefusal::Unknown));
        }
        ports.competencies().archive(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::CompetencyArchived,
            subject: format!("performance_competency:{id}"),
            meta: json!({ "competency_id": id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Replaces the set a cycle reviews on, until reviews start. What it already holds keeps the copy
/// it took; what is new is copied from the library now.
pub async fn set_for_cycle(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    cycle_id: u64,
    choices: Vec<CompetencyChoice>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(CompetencyRefusal::Unknown));
        };
        if !matches!(
            cycle.status,
            CycleStatus::Draft | CycleStatus::GoalSetting | CycleStatus::InProgress
        ) {
            return Ok(Err(CompetencyRefusal::Frozen));
        }
        let library = ports.competencies().all(scope).await?;
        let held = ports.cycles().competencies(scope, cycle_id).await?;
        let mut chosen: Vec<CycleCompetency> = Vec::with_capacity(choices.len());
        for choice in choices {
            let target_name = match choice.target {
                CompetencyTarget::All => String::new(),
                _ => choice.target_name.trim().to_owned(),
            };
            let repeated = chosen.iter().any(|one| {
                one.competency_id == choice.competency_id
                    && one.target == choice.target
                    && one.target_name.eq_ignore_ascii_case(&target_name)
            });
            if repeated || choice.target != CompetencyTarget::All && target_name.is_empty() {
                return Ok(Err(CompetencyRefusal::BadTarget));
            }
            let kept = held.iter().find(|one| one.competency_id == choice.competency_id);
            let copy = match kept {
                Some(kept) => (kept.name.clone(), kept.description.clone(), kept.levels.clone()),
                None => {
                    let Some(found) = library
                        .iter()
                        .find(|one| one.id == choice.competency_id && !one.archived)
                    else {
                        return Ok(Err(CompetencyRefusal::Unknown));
                    };
                    let details = found.details.clone();
                    (details.name, details.description, details.levels)
                }
            };
            chosen.push(CycleCompetency {
                competency_id: choice.competency_id,
                target: choice.target,
                target_name,
                name: copy.0,
                description: copy.1,
                levels: copy.2,
            });
        }
        if chosen == held {
            return Ok(Ok(()));
        }
        ports.cycles().replace_competencies(scope, cycle_id, &chosen).await?;
        let entry = AuditEntry {
            action: AuditAction::CycleCompetenciesSaved,
            subject: format!("performance_cycle:{cycle_id}"),
            meta: json!({ "cycle_id": cycle_id, "competencies": chosen.len() }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}
