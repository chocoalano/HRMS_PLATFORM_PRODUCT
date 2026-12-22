//! What the answers add up to, once reviews have closed and nothing more can arrive: before and
//! after one answer would otherwise give that answer away. Only groups large enough are ever
//! counted or quoted, so no figure here includes a group that is hidden.
//!
//! What is computed here is kept as it stood when reviews closed; what is shown afterwards is read
//! from what was kept.

use std::collections::HashMap;

use serde_json::json;

use super::calibrate_results;
use super::manage_goals::progress;
use super::manage_participants;
use crate::domains::performance::application::ports::{Journal, Ports};
use crate::domains::performance::domain::repositories::{
    CycleRepository, GoalRepository, ResultRepository, ReviewRepository,
};
use crate::domains::performance::domain::{
    Answers, Assignment, AuditAction, AuditEntry, Calibration, CompetencyResult, Cycle, CycleCompetency, Decimal,
    Group, GroupScore, Participant, PlanStatus, Relation, ResultRecord, ResultSheet, ReviewRefusal, ShownGroup, Viewer,
    policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, ReviewRefusal>>;

/// One person's score in a cycle, from 1 to 5. A part that could not be computed is `None`.
#[derive(Clone, Debug)]
pub struct Score {
    pub employee_id: u64,
    /// From the achievement of an approved set of goals.
    pub kpi: Option<Decimal>,
    /// From the groups that may be shown.
    pub competency: Option<Decimal>,
    pub final_score: Option<Decimal>,
    pub groups: Vec<ShownGroup>,
}

/// Each relation's answers about one person: those kept under a name, and the anonymous ones.
async fn answers_about(
    ports: &impl Ports,
    scope: TenantScope,
    cycle_id: u64,
    subject: u64,
    assignments: &[Assignment],
) -> laravel::Result<HashMap<Relation, Vec<Answers>>> {
    let mut found: HashMap<Relation, Vec<Answers>> = HashMap::new();
    for one in assignments
        .iter()
        .filter(|one| one.subject_employee_id == subject && one.submitted && !one.relation.anonymous())
    {
        if let Some(answers) = &one.answers {
            found.entry(one.relation).or_default().push(answers.clone());
        }
    }
    for one in ports.reviews().anonymous(scope, cycle_id, subject).await? {
        found.entry(one.relation).or_default().push(one.answers);
    }

    Ok(found)
}

/// The points and number of scores these answers give, for one competency or for all.
fn tally<'a>(answers: impl Iterator<Item = &'a Answers>, competency: Option<u64>) -> (u64, u64) {
    answers
        .flat_map(|one| &one.ratings)
        .filter(|rating| competency.is_none_or(|id| rating.competency_id == id))
        .filter_map(|rating| rating.score)
        .fold((0, 0), |(points, ratings), score| {
            (points + u64::from(score), ratings + 1)
        })
}

fn shown_groups(cycle: &Cycle, answers: &HashMap<Relation, Vec<Answers>>) -> Vec<ShownGroup> {
    let weights = cycle.details.settings.relation_weights;
    let groups: Vec<GroupScore> = [
        (Relation::Own, weights.self_assessment),
        (Relation::Manager, weights.manager),
        (Relation::Peer, weights.peer),
        (Relation::Subordinate, weights.subordinate),
    ]
    .into_iter()
    .filter_map(|(relation, weight)| {
        let theirs = answers.get(&relation)?;
        let (points, ratings) = tally(theirs.iter(), None);

        Some(GroupScore {
            relation,
            weight,
            responses: u32::try_from(theirs.len()).unwrap_or(u32::MAX),
            points,
            ratings,
        })
    })
    .collect();

    policies::combine_groups(&groups, cycle.details.settings.anonymity_threshold)
}

fn counted(groups: impl Iterator<Item = (Group, u32, Option<Decimal>)>) -> Option<Decimal> {
    let scored: Vec<(Group, u32, Decimal)> = groups
        .filter_map(|(group, weight, score)| Some((group, weight, score?)))
        .collect();

    policies::competency_score(&scored)
}

async fn score_of(
    ports: &impl Ports,
    scope: TenantScope,
    cycle: &Cycle,
    participant: &Participant,
    groups: Vec<ShownGroup>,
) -> laravel::Result<Score> {
    let goals = ports
        .goals()
        .of_employee(scope, cycle.id, participant.employee_id)
        .await?;
    let cap = Decimal::whole(i64::from(cycle.details.settings.achievement_cap));
    // Goals nobody approved are not measured against.
    let kpi = (participant.plan.status == PlanStatus::Approved && !goals.is_empty())
        .then(|| policies::scale_score(progress(cycle, &goals), cap));
    let competency = counted(groups.iter().map(|one| (one.group, one.weight, one.score)));

    Ok(Score {
        employee_id: participant.employee_id,
        kpi,
        competency,
        final_score: policies::final_score(kpi, competency, &cycle.details.settings),
        groups,
    })
}

fn competency_result(
    competency: &CycleCompetency,
    groups: &[ShownGroup],
    answers: &HashMap<Relation, Vec<Answers>>,
) -> CompetencyResult {
    let id = competency.competency_id;
    let mut means = Vec::new();
    let mut comments = Vec::new();
    for group in groups {
        let pool = || {
            policies::relations_of(group.group)
                .iter()
                .filter_map(|relation| answers.get(relation))
                .flatten()
        };
        let (points, ratings) = tally(pool(), Some(id));
        if let Some(mean) = policies::mean(points, ratings) {
            means.push((group.group, group.weight, mean));
        }
        let mut written: Vec<String> = pool()
            .flat_map(|one| &one.ratings)
            .filter(|rating| rating.competency_id == id && !rating.comment.is_empty())
            .map(|rating| rating.comment.clone())
            .collect();
        written.sort();
        comments.extend(written.into_iter().map(|text| (group.group, text)));
    }

    CompetencyResult {
        competency_id: id,
        name: competency.name.clone(),
        score: policies::competency_score(&means),
        groups: means.into_iter().map(|(group, _, mean)| (group, mean)).collect(),
        comments,
    }
}

/// Everything kept of one person: the competencies with what the groups shown gave and wrote.
fn sheet_of(
    participant: &Participant,
    chosen: &[CycleCompetency],
    answers: &HashMap<Relation, Vec<Answers>>,
    groups: Vec<ShownGroup>,
) -> ResultSheet {
    let competencies = policies::competencies_for(
        participant.department.as_deref(),
        participant.position.as_deref(),
        chosen,
    )
    .into_iter()
    .map(|one| competency_result(one, &groups, answers))
    .collect();
    let mut summaries = Vec::new();
    for group in &groups {
        let mut written: Vec<String> = policies::relations_of(group.group)
            .iter()
            .filter_map(|relation| answers.get(relation))
            .flatten()
            .filter(|one| !one.summary.is_empty())
            .map(|one| one.summary.clone())
            .collect();
        written.sort();
        summaries.extend(written.into_iter().map(|text| (group.group, text)));
    }

    ResultSheet {
        groups,
        competencies,
        summaries,
    }
}

/// Every participant's score and what stands behind it, as of now.
pub(super) async fn full(
    ports: &impl Ports,
    tenant: &Tenant,
    cycle: &Cycle,
) -> laravel::Result<Vec<(Participant, Score, ResultSheet)>> {
    let scope = TenantScope::of(tenant);
    let assignments = ports.reviews().assignments(scope, cycle.id).await?;
    let chosen = ports.cycles().competencies(scope, cycle.id).await?;
    let mut found = Vec::new();
    for participant in manage_participants::current(ports, tenant, cycle).await? {
        let answers = answers_about(ports, scope, cycle.id, participant.employee_id, &assignments).await?;
        let groups = shown_groups(cycle, &answers);
        let score = score_of(ports, scope, cycle, &participant, groups.clone()).await?;
        let sheet = sheet_of(&participant, &chosen, &answers, groups);
        found.push((participant, score, sheet));
    }

    Ok(found)
}

/// Every participant's score, once reviews have closed. For what follows reviews; who may see it is
/// the caller's to decide.
pub async fn computed(ports: &impl Ports, tenant: &Tenant, cycle: &Cycle) -> Done<Vec<Score>> {
    if !cycle.status.reviews_closed() {
        return Ok(Err(ReviewRefusal::NotYet));
    }

    Ok(Ok(full(ports, tenant, cycle)
        .await?
        .into_iter()
        .map(|(_, score, _)| score)
        .collect()))
}

/// The kept results for whoever keeps performance. Their own is left out: they see it when
/// everyone does.
pub async fn results(ports: &impl Ports, tenant: &Tenant, viewer: &Viewer, cycle: &Cycle) -> Done<Vec<ResultRecord>> {
    if !viewer.manages {
        return Ok(Err(ReviewRefusal::Unknown));
    }
    if !cycle.status.reviews_closed() {
        return Ok(Err(ReviewRefusal::NotYet));
    }
    calibrate_results::ensure(ports, tenant, cycle).await?;
    let all = ports.results().results(TenantScope::of(tenant), cycle.id).await?;

    Ok(Ok(all
        .into_iter()
        .filter(|one| Some(one.employee_id) != viewer.employee_id)
        .collect()))
}

/// One person's results with every change the committee made, for whoever keeps performance and is
/// not that person; each look is kept in the audit trail.
pub async fn sheet(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    viewer: &Viewer,
    cycle: &Cycle,
    employee_id: u64,
) -> Done<(ResultRecord, Vec<Calibration>)> {
    if !viewer.manages || viewer.employee_id == Some(employee_id) {
        return Ok(Err(ReviewRefusal::Unknown));
    }
    if !cycle.status.reviews_closed() {
        return Ok(Err(ReviewRefusal::NotYet));
    }
    calibrate_results::ensure(ports, tenant, cycle).await?;
    let scope = TenantScope::of(tenant);
    let Some(result) = ports.results().result(scope, cycle.id, employee_id).await? else {
        return Ok(Err(ReviewRefusal::Unknown));
    };
    let history = ports.results().calibrations(scope, cycle.id, employee_id).await?;
    let entry = AuditEntry {
        action: AuditAction::ResultViewed,
        subject: format!("employee:{employee_id}"),
        meta: json!({ "cycle_id": cycle.id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Ok((result, history)))
}
