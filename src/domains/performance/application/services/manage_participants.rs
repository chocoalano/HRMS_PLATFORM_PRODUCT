//! Who takes part in a cycle. Their manager is the one the reporting line names today, so that
//! what waits for a manager, a plan or a review, moves to the new one; what was already answered
//! or sent stays as it was.

use std::collections::HashMap;

use laravel::db;
use laravel::str;
use serde_json::json;

use super::{manage_goals, manage_peers, run_reviews};
use crate::domains::organization::{People as _, Person, Ports as _, ReportingLine, manage_reporting, manager_on};
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::{CycleRepository, GoalRepository, ReviewRepository};
use crate::domains::performance::domain::{
    Assignment, AuditAction, AuditEntry, Cycle, CycleRefusal, CycleStatus, NewParticipant, PARTICIPANTS_CHANGED,
    Participant, ParticipantScope, PlanStatus, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CycleRefusal>>;

/// Where the person who answers goals looks.
pub(super) const TEAM_LINK: &str = "/performance/team-goals";
/// Where a person looks at their own.
pub(super) const OWN_LINK: &str = "/performance/my-goals";

/// Everyone with a record, by employee id.
pub async fn people(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Person>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person))
        .collect())
}

/// Tells the manager of a plan that waits for them, once per time it was sent.
pub(super) async fn tell_manager(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
    participant: &Participant,
    people: &HashMap<u64, Person>,
) -> laravel::Result<()> {
    let Some(manager) = participant.manager_employee_id.and_then(|id| people.get(&id)) else {
        return Ok(());
    };
    let Some(account) = manager.user_id else {
        return Ok(());
    };
    let name = people
        .get(&participant.employee_id)
        .map(|one| one.name.as_str())
        .unwrap_or_default();
    // A key of its own each time: a plan that comes back to a manager is told to them again.
    let key = format!(
        "performance:submitted:{}:{}:{}",
        cycle.id,
        participant.employee_id,
        str::uuid()
    );
    let title = format!("Target {name} menunggu persetujuan Anda");
    let link = format!("{TEAM_LINK}?cycle={}&employee={}", cycle.id, participant.employee_id);

    ports.team().notify(tenant, account, &key, &title, Some(&link)).await
}

/// The manager reviews of a cycle that is taking reviews; none otherwise.
async fn manager_reviews(ports: &impl Ports, scope: TenantScope, cycle: &Cycle) -> laravel::Result<Vec<Assignment>> {
    if !cycle.status.takes_reviews() {
        return Ok(Vec::new());
    }

    ports.reviews().manager_reviews(scope, cycle.id).await
}

/// Moves the participant under the manager the reporting line names today, unless the cycle's
/// results are out. A plan that waits is brought to the new manager, and nothing is left asked of
/// the old one. While reviews run, a manager review that could not be asked for before is now.
async fn follow_line(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
    lines: &[ReportingLine],
    people: &HashMap<u64, Person>,
    reviews: &[Assignment],
    mut participant: Participant,
) -> laravel::Result<Participant> {
    let manager = manager_on(lines, participant.employee_id, tenancy::today());
    if matches!(cycle.status, CycleStatus::Published | CycleStatus::Closed) {
        return Ok(participant);
    }
    if manager == participant.manager_employee_id {
        // Their manager may only now have started, though the line has not changed since.
        if cycle.status.takes_reviews() && run_reviews::behind(cycle, &participant, people, reviews) {
            db::transaction(async |_| run_reviews::follow_manager(ports, tenant, cycle.id, &participant, people).await)
                .await?;
        }

        return Ok(participant);
    }
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        // The cycle is held first, as every writer of goals and reviews does.
        ports.cycles().lock(scope, cycle.id).await?;
        // Another request may have moved them while this one waited.
        let Some(held) = ports
            .cycles()
            .participant(scope, cycle.id, participant.employee_id)
            .await?
        else {
            return Ok(participant.clone());
        };
        if held.manager_employee_id == manager {
            return Ok(held);
        }
        let before = held.manager_employee_id;
        manage_goals::settle_question(ports, tenant, &held).await?;
        manage_peers::let_go(ports, tenant, &held).await?;
        participant = held;
        participant.manager_employee_id = manager;
        ports.cycles().set_manager(scope, participant.id, manager).await?;
        let entry = AuditEntry {
            action: AuditAction::ParticipantManagerChanged,
            subject: format!("performance_cycle:{}", cycle.id),
            meta: json!({ "employee_id": participant.employee_id, "from": before, "to": manager }),
        };
        ports.journal().audit(tenant, None, entry).await?;
        if participant.plan.status == PlanStatus::Submitted {
            tell_manager(ports, tenant, cycle, &participant, people).await?;
        }
        if cycle.status.takes_reviews() {
            run_reviews::follow_manager(ports, tenant, cycle.id, &participant, people).await?;
        }

        Ok::<_, laravel::Error>(participant.clone())
    })
    .await
}

/// Everyone taking part, under today's managers.
pub async fn current(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle) -> laravel::Result<Vec<Participant>> {
    let scope = TenantScope::of(tenant);
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let people = people(ports, scope).await?;
    let reviews = manager_reviews(ports, scope, cycle).await?;
    let mut participants = Vec::new();
    for one in ports.cycles().participants(scope, cycle.id).await? {
        participants.push(follow_line(ports, tenant, cycle, &lines, &people, &reviews, one).await?);
    }

    Ok(participants)
}

/// One participant under today's manager, or `None` when the employee does not take part.
pub async fn current_one(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
    employee_id: u64,
) -> laravel::Result<Option<Participant>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.cycles().participant(scope, cycle.id, employee_id).await? else {
        return Ok(None);
    };
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let people = people(ports, scope).await?;
    let reviews = manager_reviews(ports, scope, cycle).await?;

    Ok(Some(
        follow_line(ports, tenant, cycle, &lines, &people, &reviews, found).await?,
    ))
}

/// Whether people may still be added to or taken out of the cycle.
fn open_for_changes(cycle: &Cycle) -> bool {
    matches!(
        cycle.status,
        CycleStatus::Draft | CycleStatus::GoalSetting | CycleStatus::InProgress
    )
}

/// Adds these people, leaving those already there. Call it in a transaction holding the cycle.
async fn add_people(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cycle: &Cycle,
    chosen: Vec<Person>,
) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let already: Vec<u64> = ports
        .cycles()
        .participants(scope, cycle.id)
        .await?
        .into_iter()
        .map(|one| one.employee_id)
        .collect();
    let new: Vec<Person> = chosen.into_iter().filter(|one| !already.contains(&one.id)).collect();
    if new.is_empty() {
        return Ok(0);
    }
    let today = tenancy::today();
    let ids: Vec<u64> = new.iter().map(|one| one.id).collect();
    for person in new {
        let participant = NewParticipant {
            employee_id: person.id,
            manager_employee_id: manager_on(&lines, person.id, today),
            department: person.department,
            position: person.position,
            branch: person.branch,
        };
        ports.cycles().add_participant(scope, cycle.id, participant).await?;
    }
    let subject = format!("performance_cycle:{}", cycle.id);
    let meta = json!({ "cycle_id": cycle.id, "added": ids });
    let entry = AuditEntry {
        action: AuditAction::ParticipantsAdded,
        subject: subject.clone(),
        meta: meta.clone(),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;
    ports
        .journal()
        .publish(tenant, Some(actor), PARTICIPANTS_CHANGED, &subject, meta)
        .await?;

    Ok(ids.len())
}

/// Those the cycle's scope and cut-off day take in.
pub(super) async fn fill(ports: &impl Ports, tenant: &Tenant, actor: &User, cycle: &Cycle) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let chosen = people(ports, scope)
        .await?
        .into_values()
        .filter(|person| policies::eligible(person, cycle.details.join_until, &cycle.details.scope))
        .collect();

    add_people(ports, tenant, actor, cycle, chosen).await
}

/// Adds everyone the scope takes in who is not there yet, and says how many.
pub async fn add_from_scope(ports: &impl Ports, tenant: &Tenant, actor: &User, cycle_id: u64) -> Done<usize> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(CycleRefusal::Unknown));
        };
        if !open_for_changes(&cycle) {
            return Ok(Err(CycleRefusal::Frozen));
        }

        Ok(Ok(fill(ports, tenant, actor, &cycle).await?))
    })
    .await
}

/// Adds these people, who may be outside the scope but not outside the cut-off day, all of them or
/// none, and says how many.
pub async fn add(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    cycle_id: u64,
    mut employee_ids: Vec<u64>,
) -> Done<usize> {
    let scope = TenantScope::of(tenant);
    employee_ids.sort_unstable();
    employee_ids.dedup();

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(CycleRefusal::Unknown));
        };
        if !open_for_changes(&cycle) {
            return Ok(Err(CycleRefusal::Frozen));
        }
        let mut people = people(ports, scope).await?;
        let chosen: Vec<Person> = employee_ids
            .iter()
            .filter_map(|id| people.remove(id))
            .filter(|person| policies::eligible(person, cycle.details.join_until, &ParticipantScope::All))
            .collect();
        if chosen.len() < employee_ids.len() {
            return Ok(Err(CycleRefusal::NotEligible));
        }
        let participants = ports.cycles().participants(scope, cycle.id).await?;
        if participants.iter().any(|one| employee_ids.contains(&one.employee_id)) {
            return Ok(Err(CycleRefusal::AlreadyParticipant));
        }

        Ok(Ok(add_people(ports, tenant, actor, &cycle, chosen).await?))
    })
    .await
}

/// Takes someone with no goals out of the cycle.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, actor: &User, cycle_id: u64, employee_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(CycleRefusal::Unknown));
        };
        if !open_for_changes(&cycle) {
            return Ok(Err(CycleRefusal::Frozen));
        }
        let Some(participant) = ports.cycles().participant(scope, cycle_id, employee_id).await? else {
            return Ok(Err(CycleRefusal::Unknown));
        };
        if !ports
            .goals()
            .of_employee(scope, cycle_id, employee_id)
            .await?
            .is_empty()
        {
            return Ok(Err(CycleRefusal::HasGoals));
        }
        ports.cycles().remove_participant(scope, participant.id).await?;
        let subject = format!("performance_cycle:{cycle_id}");
        let meta = json!({ "cycle_id": cycle_id, "removed": [employee_id] });
        let entry = AuditEntry {
            action: AuditAction::ParticipantRemoved,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(actor), PARTICIPANTS_CHANGED, &subject, meta)
            .await?;

        Ok(Ok(()))
    })
    .await
}
