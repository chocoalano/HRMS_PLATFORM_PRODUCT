//! Goals: the company's and departments', and each person's set, which adds up to 100, is sent to
//! their manager, and is sent again when it changes after it was approved.

use std::collections::{HashMap, HashSet};

use laravel::db;
use serde_json::json;

use super::manage_participants;
use super::manage_participants::{OWN_LINK, people};
use crate::domains::performance::application::commands::Drafting;
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::{CheckinRepository, CycleRepository, GoalRepository};
use crate::domains::performance::domain::{
    AuditAction, AuditEntry, Checkin, Cycle, CycleStatus, Decimal, GOAL_REMOVED, GOAL_SAVED, Goal, GoalDetails,
    GoalLevel, GoalRefusal, NewGoal, NewPlanReview, PLAN_APPROVED, PLAN_RETURNED, PLAN_SUBMITTED, Participant,
    PlanAction, PlanReview, PlanState, PlanStatus, SnapshotGoal, Viewer, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, GoalRefusal>>;

const MAX_DECISION_NOTE: usize = 500;

/// One person's goals in a cycle, with what was recorded and answered.
pub struct Plan {
    pub cycle: Cycle,
    pub participant: Participant,
    pub goals: Vec<Goal>,
    pub checkins: Vec<Checkin>,
    pub reviews: Vec<PlanReview>,
}

impl Plan {
    /// The weighted achievement of the person's goals, in percent.
    pub fn progress(&self) -> Decimal {
        progress(&self.cycle, &self.goals)
    }

    pub fn total_weight(&self) -> u32 {
        self.goals.iter().map(|goal| goal.weight).sum()
    }
}

/// The weighted achievement of a set of goals under the cycle's cap, in percent.
pub fn progress(cycle: &Cycle, goals: &[Goal]) -> Decimal {
    let cap = Decimal::whole(i64::from(cycle.details.settings.achievement_cap));
    let each: Vec<(u32, Decimal)> = goals
        .iter()
        .map(|goal| (goal.weight, policies::goal_achievement(&goal.measures, cap)))
        .collect();

    policies::weighted_score(&each)
}

/// The cycles that have opened in which the person takes part, the newest first.
pub async fn cycles_of(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Cycle>> {
    let theirs: HashSet<u64> = ports
        .cycles()
        .participations(scope, employee_id)
        .await?
        .into_iter()
        .map(|one| one.cycle_id)
        .collect();

    Ok(ports
        .cycles()
        .list(scope)
        .await?
        .into_iter()
        .filter(|cycle| cycle.status != CycleStatus::Draft && theirs.contains(&cycle.id))
        .collect())
}

/// The cycles that have opened in which someone answers to this person.
pub async fn cycles_managed_by(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
) -> laravel::Result<Vec<Cycle>> {
    let theirs: HashSet<u64> = ports
        .cycles()
        .cycles_managed_by(scope, employee_id)
        .await?
        .into_iter()
        .collect();

    Ok(ports
        .cycles()
        .list(scope)
        .await?
        .into_iter()
        .filter(|cycle| cycle.status != CycleStatus::Draft && theirs.contains(&cycle.id))
        .collect())
}

/// One person's plan, for them, their manager or whoever keeps performance; to anyone else there
/// is nothing there.
pub async fn plan(ports: &impl Ports, tenant: &Tenant, viewer: &Viewer, cycle_id: u64, employee_id: u64) -> Done<Plan> {
    let scope = TenantScope::of(tenant);
    let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
        return Ok(Err(GoalRefusal::Unknown));
    };
    let Some(participant) = manage_participants::current_one(ports, tenant, &cycle, employee_id).await? else {
        return Ok(Err(GoalRefusal::Unknown));
    };
    if !policies::may_see(viewer, &participant) {
        return Ok(Err(GoalRefusal::Unknown));
    }
    let goals = ports.goals().of_employee(scope, cycle_id, employee_id).await?;
    let ids: Vec<u64> = goals.iter().map(|goal| goal.id).collect();

    Ok(Ok(Plan {
        checkins: ports.checkins().of_goals(scope, &ids).await?,
        reviews: ports.goals().reviews(scope, cycle_id, employee_id).await?,
        goals,
        cycle,
        participant,
    }))
}

/// The company and department goals of a cycle, with what was recorded for them.
pub async fn shared_goals(
    ports: &impl Ports,
    scope: TenantScope,
    cycle_id: u64,
) -> laravel::Result<(Vec<Goal>, Vec<Checkin>)> {
    let goals = ports.goals().shared(scope, cycle_id).await?;
    let ids: Vec<u64> = goals.iter().map(|goal| goal.id).collect();
    let checkins = ports.checkins().of_goals(scope, &ids).await?;

    Ok((goals, checkins))
}

/// Everyone taking part, under today's managers, each with their goals.
pub async fn members(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
) -> laravel::Result<Vec<(Participant, Vec<Goal>)>> {
    let participants = manage_participants::current(ports, tenant, cycle).await?;
    let mut goals: HashMap<u64, Vec<Goal>> = HashMap::new();
    for goal in ports.goals().of_cycle(TenantScope::of(tenant), cycle.id).await? {
        if let Some(employee) = goal.employee_id {
            goals.entry(employee).or_default().push(goal);
        }
    }

    Ok(participants
        .into_iter()
        .map(|participant| {
            let theirs = goals.remove(&participant.employee_id).unwrap_or_default();
            (participant, theirs)
        })
        .collect())
}

/// The person's set goes back to draft once it is changed, and the question it asked is settled.
async fn reopen(ports: &impl Ports, tenant: &Tenant, participant: &Participant) -> laravel::Result<()> {
    if participant.plan.status == PlanStatus::Draft {
        return Ok(());
    }
    let plan = PlanState {
        status: PlanStatus::Draft,
        note: None,
        submitted_on: None,
        ..participant.plan.clone()
    };
    ports
        .cycles()
        .set_plan(TenantScope::of(tenant), participant.id, &plan)
        .await?;
    settle_question(ports, tenant, participant).await
}

/// Marks what was asked about the set, and each reminder of it, as dealt with, whoever was asked.
pub(super) async fn settle_question(
    ports: &impl Ports,
    tenant: &Tenant,
    participant: &Participant,
) -> laravel::Result<()> {
    for asked in ["submitted", "decide"] {
        let key = format!(
            "performance:{asked}:{}:{}",
            participant.cycle_id, participant.employee_id
        );
        ports.team().settle_under(tenant, &key).await?;
    }

    Ok(())
}

async fn note_change(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    action: AuditAction,
    goal_id: u64,
    cycle_id: u64,
    employee_id: Option<u64>,
) -> laravel::Result<()> {
    let subject = format!("performance_goal:{goal_id}");
    let meta = json!({ "goal_id": goal_id, "cycle_id": cycle_id, "employee_id": employee_id });
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta: meta.clone(),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;
    let event = if matches!(action, AuditAction::GoalRemoved) {
        GOAL_REMOVED
    } else {
        GOAL_SAVED
    };

    ports.journal().publish(tenant, Some(user), event, &subject, meta).await
}

/// Whether the parent is a goal above this one in the same cycle.
async fn parent_fits(
    ports: &impl Ports,
    scope: TenantScope,
    cycle_id: u64,
    level: GoalLevel,
    department: Option<&str>,
    parent_id: Option<u64>,
) -> laravel::Result<bool> {
    let Some(parent_id) = parent_id else {
        return Ok(true);
    };

    Ok(ports.goals().find(scope, parent_id).await?.is_some_and(|parent| {
        parent.cycle_id == cycle_id
            && policies::may_parent(level, department, parent.level, parent.department.as_deref())
    }))
}

fn trimmed(mut details: GoalDetails) -> GoalDetails {
    details.title = details.title.split_whitespace().collect::<Vec<_>>().join(" ");
    details.description = details.description.trim().to_owned();
    for measure in &mut details.measures {
        measure.title = measure.title.trim().to_owned();
        measure.unit = measure.unit.trim().to_owned();
    }
    // A KPI is its one measure, which carries its name.
    if details.kind == crate::domains::performance::domain::GoalKind::Kpi
        && let Some(measure) = details.measures.first_mut()
    {
        measure.title.clone_from(&details.title);
    }

    details
}

/// Writes a goal. The same form sent twice makes one. An individual's goal takes their set back to
/// draft.
pub async fn create(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    cycle_id: u64,
    asked: Drafting,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let level = asked.level;
    let mut details = trimmed(asked.details);
    if level != GoalLevel::Individual {
        details.weight = 0;
    }
    for measure in &mut details.measures {
        measure.id = None;
    }
    if let Err(refusal) = policies::validate_goal(&details, level) {
        return Ok(Err(refusal));
    }

    let made = db::transaction(async |_| {
        // Held before anything is read, so that the stage cannot change under the write.
        ports.cycles().lock(scope, cycle_id).await?;
        if let Some(key) = &asked.client_key
            && let Some(made) = ports.goals().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(Ok(made));
        }
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(GoalRefusal::Unknown));
        };
        let participant = match (level, asked.employee_id) {
            (GoalLevel::Individual, Some(employee)) => {
                let Some(participant) = manage_participants::current_one(ports, tenant, &cycle, employee).await? else {
                    return Ok(Err(GoalRefusal::NotParticipant));
                };
                if !policies::may_edit(viewer, &participant) {
                    return Ok(Err(if policies::may_see(viewer, &participant) {
                        GoalRefusal::NotTheirs
                    } else {
                        GoalRefusal::Unknown
                    }));
                }
                if !cycle.status.takes_goals() {
                    return Ok(Err(GoalRefusal::Closed));
                }
                Some(participant)
            }
            (GoalLevel::Individual, None) => return Ok(Err(GoalRefusal::NotParticipant)),
            _ => {
                if !viewer.manages {
                    return Ok(Err(GoalRefusal::NotTheirs));
                }
                if !(cycle.status == CycleStatus::Draft || cycle.status.takes_goals()) {
                    return Ok(Err(GoalRefusal::Closed));
                }
                None
            }
        };
        let department = match level {
            GoalLevel::Company => None,
            GoalLevel::Department => {
                let named = asked
                    .department
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty());
                if named.is_none() {
                    return Ok(Err(GoalRefusal::BadDepartment));
                }
                named.map(str::to_owned)
            }
            GoalLevel::Individual => participant.as_ref().and_then(|one| one.department.clone()),
        };
        if !parent_fits(ports, scope, cycle_id, level, department.as_deref(), details.parent_id).await? {
            return Ok(Err(GoalRefusal::BadParent));
        }
        let id = ports
            .goals()
            .add(
                scope,
                NewGoal {
                    cycle_id,
                    level,
                    department: department.filter(|_| level == GoalLevel::Department),
                    employee_id: participant.as_ref().map(|one| one.employee_id),
                    details: details.clone(),
                    client_key: asked.client_key.clone(),
                    created_by_sub: user.sub.clone(),
                },
            )
            .await?;
        if let Some(participant) = &participant {
            reopen(ports, tenant, participant).await?;
        }
        note_change(
            ports,
            tenant,
            user,
            AuditAction::GoalCreated,
            id,
            cycle_id,
            participant.map(|one| one.employee_id),
        )
        .await?;

        Ok::<_, laravel::Error>(Ok(id))
    })
    .await;

    match made {
        // The same form at the same moment.
        Err(error) if db::is_unique_violation(&error) => {
            let made = match &asked.client_key {
                Some(key) => ports.goals().by_client_key(scope, &user.sub, key).await?,
                None => None,
            };
            made.map_or(Err(error), |id| Ok(Ok(id)))
        }
        other => other,
    }
}

/// The goal, when the person may change it now, with the participant it belongs to.
async fn changeable(
    ports: &impl Ports,
    tenant: &Tenant,
    viewer: &Viewer,
    goal_id: u64,
) -> Done<(Goal, Cycle, Option<Participant>)> {
    let scope = TenantScope::of(tenant);
    let Some(goal) = ports.goals().find(scope, goal_id).await? else {
        return Ok(Err(GoalRefusal::Unknown));
    };
    ports.cycles().lock(scope, goal.cycle_id).await?;
    // Read again: it may have been changed while this waited.
    let Some(goal) = ports.goals().find(scope, goal_id).await? else {
        return Ok(Err(GoalRefusal::Unknown));
    };
    let Some(cycle) = ports.cycles().find(scope, goal.cycle_id).await? else {
        return Ok(Err(GoalRefusal::Unknown));
    };
    let participant = match goal.employee_id {
        Some(employee) => {
            let Some(participant) = manage_participants::current_one(ports, tenant, &cycle, employee).await? else {
                return Ok(Err(GoalRefusal::Unknown));
            };
            if !policies::may_edit(viewer, &participant) {
                return Ok(Err(if policies::may_see(viewer, &participant) {
                    GoalRefusal::NotTheirs
                } else {
                    GoalRefusal::Unknown
                }));
            }
            if !cycle.status.takes_goals() {
                return Ok(Err(GoalRefusal::Closed));
            }
            Some(participant)
        }
        None => {
            if !viewer.manages {
                return Ok(Err(GoalRefusal::NotTheirs));
            }
            if !(cycle.status == CycleStatus::Draft || cycle.status.takes_goals()) {
                return Ok(Err(GoalRefusal::Closed));
            }
            None
        }
    };

    Ok(Ok((goal, cycle, participant)))
}

fn same(goal: &Goal, details: &GoalDetails) -> bool {
    goal.parent_id == details.parent_id
        && goal.kind == details.kind
        && goal.title == details.title
        && goal.description == details.description
        && goal.weight == details.weight
        && goal.measures.len() == details.measures.len()
        && goal.measures.iter().zip(&details.measures).all(|(kept, asked)| {
            asked.id == Some(kept.id)
                && asked.title == kept.title
                && asked.direction == kept.direction
                && asked.target == kept.target
                && asked.unit == kept.unit
        })
}

/// Rewrites a goal. Changing a person's takes their set back to draft, to be sent again.
pub async fn update(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    goal_id: u64,
    details: GoalDetails,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let (goal, _, participant) = match changeable(ports, tenant, viewer, goal_id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut details = trimmed(details);
        if goal.level != GoalLevel::Individual {
            details.weight = 0;
        }
        // A KPI's one measure stays the same measure, whatever the form sends.
        if details.kind == goal.kind
            && details.kind == crate::domains::performance::domain::GoalKind::Kpi
            && let Some(measure) = details.measures.first_mut()
        {
            measure.id = goal.measures.first().map(|one| one.id);
        }
        // A measure this goal does not have is a new one.
        for measure in &mut details.measures {
            if !goal.measures.iter().any(|one| Some(one.id) == measure.id) {
                measure.id = None;
            }
        }
        if let Err(refusal) = policies::validate_goal(&details, goal.level) {
            return Ok(Err(refusal));
        }
        if same(&goal, &details) {
            return Ok(Ok(()));
        }
        let department = match &participant {
            Some(participant) => participant.department.clone(),
            None => goal.department.clone(),
        };
        if details.parent_id == Some(goal.id)
            || !parent_fits(
                ports,
                scope,
                goal.cycle_id,
                goal.level,
                department.as_deref(),
                details.parent_id,
            )
            .await?
        {
            return Ok(Err(GoalRefusal::BadParent));
        }
        ports.goals().update(scope, goal.id, &details).await?;
        if let Some(participant) = &participant {
            reopen(ports, tenant, participant).await?;
        }
        note_change(
            ports,
            tenant,
            user,
            AuditAction::GoalUpdated,
            goal.id,
            goal.cycle_id,
            goal.employee_id,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Removes a goal with no recorded progress.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, user: &User, viewer: &Viewer, goal_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let (goal, _, participant) = match changeable(ports, tenant, viewer, goal_id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if !ports.checkins().of_goals(scope, &[goal.id]).await?.is_empty() {
            return Ok(Err(GoalRefusal::HasCheckins));
        }
        ports.goals().remove(scope, goal.id).await?;
        if let Some(participant) = &participant {
            reopen(ports, tenant, participant).await?;
        }
        note_change(
            ports,
            tenant,
            user,
            AuditAction::GoalRemoved,
            goal.id,
            goal.cycle_id,
            goal.employee_id,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

fn snapshot(goals: &[Goal]) -> Vec<SnapshotGoal> {
    goals
        .iter()
        .map(|goal| SnapshotGoal {
            title: goal.title.clone(),
            weight: goal.weight,
            measures: goal
                .measures
                .iter()
                .map(|one| {
                    format!("{}: {} {}", one.title, one.target, one.unit)
                        .trim_end()
                        .to_owned()
                })
                .collect(),
        })
        .collect()
}

fn plan_entry(
    action: AuditAction,
    cycle_id: u64,
    employee_id: u64,
    version: u32,
) -> (AuditEntry, String, serde_json::Value) {
    let subject = format!("performance_plan:{cycle_id}:{employee_id}");
    let meta = json!({ "cycle_id": cycle_id, "employee_id": employee_id, "version": version });
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta: meta.clone(),
    };

    (entry, subject, meta)
}

/// Sends a person's set to their manager. Sending what already waits, or what was approved as it
/// is, changes nothing.
pub async fn submit(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    cycle_id: u64,
    employee_id: u64,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(GoalRefusal::Unknown));
        };
        let Some(participant) = manage_participants::current_one(ports, tenant, &cycle, employee_id).await? else {
            return Ok(Err(GoalRefusal::Unknown));
        };
        if !policies::may_edit(viewer, &participant) {
            return Ok(Err(if policies::may_see(viewer, &participant) {
                GoalRefusal::NotTheirs
            } else {
                GoalRefusal::Unknown
            }));
        }
        if matches!(participant.plan.status, PlanStatus::Submitted | PlanStatus::Approved) {
            return Ok(Ok(()));
        }
        if !cycle.status.takes_goals() {
            return Ok(Err(GoalRefusal::Closed));
        }
        let goals = ports.goals().of_employee(scope, cycle_id, employee_id).await?;
        let weights: Vec<u32> = goals.iter().map(|goal| goal.weight).collect();
        if let Err(refusal) = policies::total_weight(&weights) {
            return Ok(Err(refusal));
        }
        let plan = PlanState {
            status: PlanStatus::Submitted,
            note: None,
            submitted_on: Some(tenancy::today()),
            decided_on: None,
            decided_by_sub: None,
            version: participant.plan.version,
        };
        ports.cycles().set_plan(scope, participant.id, &plan).await?;
        ports
            .goals()
            .add_review(
                scope,
                NewPlanReview {
                    cycle_id,
                    employee_id,
                    action: PlanAction::Submitted,
                    version: plan.version,
                    note: None,
                    actor_sub: user.sub.clone(),
                    actor_employee_id: viewer.employee_id,
                    snapshot: snapshot(&goals),
                },
            )
            .await?;
        let (entry, subject, meta) = plan_entry(AuditAction::PlanSubmitted, cycle_id, employee_id, plan.version);
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), PLAN_SUBMITTED, &subject, meta)
            .await?;
        let people = people(ports, scope).await?;
        manage_participants::tell_manager(ports, tenant, &cycle, &participant, &people).await?;

        Ok(Ok(()))
    })
    .await
}

/// The manager, or whoever keeps performance, approves the set that waits or returns it with a
/// note. Answering the same way twice changes nothing.
#[allow(clippy::too_many_arguments)]
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    cycle_id: u64,
    employee_id: u64,
    approved: bool,
    note: Option<String>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let note = note.map(|note| note.trim().to_owned()).filter(|note| !note.is_empty());

    db::transaction(async |_| {
        ports.cycles().lock(scope, cycle_id).await?;
        let Some(cycle) = ports.cycles().find(scope, cycle_id).await? else {
            return Ok(Err(GoalRefusal::Unknown));
        };
        let Some(participant) = manage_participants::current_one(ports, tenant, &cycle, employee_id).await? else {
            return Ok(Err(GoalRefusal::Unknown));
        };
        if let Err(refusal) = policies::may_decide(viewer, &participant) {
            return Ok(Err(refusal));
        }
        let wanted = if approved {
            PlanStatus::Approved
        } else {
            PlanStatus::Returned
        };
        if participant.plan.status == wanted {
            return Ok(Ok(()));
        }
        if participant.plan.status != PlanStatus::Submitted {
            return Ok(Err(GoalRefusal::NotWaiting));
        }
        if !cycle.status.takes_goals() {
            return Ok(Err(GoalRefusal::Closed));
        }
        if note
            .as_ref()
            .is_some_and(|note| note.chars().count() > MAX_DECISION_NOTE)
        {
            return Ok(Err(GoalRefusal::LongNote));
        }
        if !approved && note.is_none() {
            return Ok(Err(GoalRefusal::NeedsNote));
        }
        let version = participant.plan.version + u32::from(approved);
        let plan = PlanState {
            status: wanted,
            version,
            note: note.clone(),
            submitted_on: participant.plan.submitted_on,
            decided_on: Some(tenancy::today()),
            decided_by_sub: Some(user.sub.clone()),
        };
        settle_question(ports, tenant, &participant).await?;
        ports.cycles().set_plan(scope, participant.id, &plan).await?;
        let goals = ports.goals().of_employee(scope, cycle_id, employee_id).await?;
        let (action, audited, event) = if approved {
            (PlanAction::Approved, AuditAction::PlanApproved, PLAN_APPROVED)
        } else {
            (PlanAction::Returned, AuditAction::PlanReturned, PLAN_RETURNED)
        };
        ports
            .goals()
            .add_review(
                scope,
                NewPlanReview {
                    cycle_id,
                    employee_id,
                    action,
                    version,
                    note: note.clone(),
                    actor_sub: user.sub.clone(),
                    actor_employee_id: viewer.employee_id,
                    snapshot: snapshot(&goals),
                },
            )
            .await?;
        let (entry, subject, meta) = plan_entry(audited, cycle_id, employee_id, version);
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), event, &subject, meta)
            .await?;
        if let Some(account) = people(ports, scope)
            .await?
            .get(&employee_id)
            .and_then(|person| person.user_id)
        {
            let reviews = ports.goals().reviews(scope, cycle_id, employee_id).await?.len();
            let key = format!("performance:decided:{cycle_id}:{employee_id}:{reviews}");
            let title = if approved {
                format!("Target Anda di {} disetujui", cycle.details.name)
            } else {
                format!("Target Anda di {} dikembalikan", cycle.details.name)
            };
            let link = format!("{OWN_LINK}?cycle={cycle_id}");
            ports.team().notify(tenant, account, &key, &title, Some(&link)).await?;
        }

        Ok(Ok(()))
    })
    .await
}
