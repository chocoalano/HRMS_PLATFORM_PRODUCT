//! Performance reports. Whoever keeps performance sees the company; a manager sees those who answer
//! to them today. Scores are read from what was kept when reviews closed, never before then, never
//! one's own before publication, and for a manager only once published.

use std::collections::{BTreeMap, HashMap};

use serde_json::json;

use super::calibrate_results;
use super::manage_action_items;
use super::manage_goals::progress;
use super::manage_participants;
use super::manage_participants::people;
use super::manage_peers::reports_of;
use super::run_reviews;
use crate::domains::organization::manage_reporting;
use crate::domains::performance::application::ports::{Journal, Ports};
use crate::domains::performance::domain::repositories::{
    CycleRepository, GoalRepository, ResultRepository, ReviewRepository,
};
use crate::domains::performance::domain::{
    ActionStatus, AuditAction, AuditEntry, Cycle, CycleStatus, Decimal, Goal, Group, Level, PlanStatus, Relation,
    ResultRecord, Viewer, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Whose figures a person may see.
#[derive(Clone, Debug)]
pub struct Audience {
    pub company: bool,
    /// Those who answer to them today, for a manager.
    pub team: Vec<u64>,
    /// Their own record, left out of every score until publication.
    pub me: Option<u64>,
}

impl Audience {
    pub fn includes(&self, employee_id: u64) -> bool {
        self.company || self.team.contains(&employee_id)
    }

    /// Nothing at all to report on.
    pub fn is_empty(&self) -> bool {
        !self.company && self.team.is_empty()
    }
}

pub async fn audience(ports: &impl Ports, scope: TenantScope, viewer: &Viewer) -> laravel::Result<Audience> {
    let mut team = Vec::new();
    if let Some(me) = viewer.employee_id.filter(|_| !viewer.manages) {
        let lines = manage_reporting::lines(ports.organization(), scope).await?;
        let people = people(ports, scope).await?;
        team = reports_of(&lines, &people, me).iter().map(|one| one.id).collect();
    }

    Ok(Audience {
        company: viewer.manages,
        team,
        me: viewer.employee_id,
    })
}

/// The cycles this audience has anything in, the newest first.
pub async fn cycles(ports: &impl Ports, scope: TenantScope, audience: &Audience) -> laravel::Result<Vec<Cycle>> {
    let mut theirs = Vec::new();
    for member in &audience.team {
        let taking = ports.cycles().participations(scope, *member).await?;
        theirs.extend(taking.into_iter().map(|one| one.cycle_id));
    }

    Ok(ports
        .cycles()
        .list(scope)
        .await?
        .into_iter()
        .filter(|cycle| cycle.status != CycleStatus::Draft && (audience.company || theirs.contains(&cycle.id)))
        .collect())
}

fn published(status: CycleStatus) -> bool {
    matches!(status, CycleStatus::Published | CycleStatus::Closed)
}

/// Whether this audience may see scores of the cycle yet.
pub fn shows_scores(audience: &Audience, status: CycleStatus) -> bool {
    if audience.company {
        status.reviews_closed()
    } else {
        published(status)
    }
}

/// The kept results this audience may see, or none while it may see no scores.
pub async fn results(
    ports: &impl Ports,
    tenant: &Tenant,
    audience: &Audience,
    cycle: &Cycle,
) -> laravel::Result<Vec<ResultRecord>> {
    if !shows_scores(audience, cycle.status) {
        return Ok(Vec::new());
    }
    calibrate_results::ensure(ports, tenant, cycle).await?;
    let all = ports.results().results(TenantScope::of(tenant), cycle.id).await?;

    Ok(all
        .into_iter()
        .filter(|one| audience.includes(one.employee_id))
        .filter(|one| published(cycle.status) || Some(one.employee_id) != audience.me)
        .collect())
}

fn mean_of(values: impl Iterator<Item = Decimal>) -> Option<Decimal> {
    let (sum, count) = values.fold((0i128, 0i128), |(sum, count), one| {
        (sum + i128::from(one.raw()), count + 1)
    });

    (count > 0).then(|| Decimal::ratio(sum, count))
}

#[derive(Clone, Debug, Default)]
pub struct GoalRow {
    pub department: Option<String>,
    pub participants: u32,
    pub with_goals: u32,
    pub approved: u32,
    /// The mean achievement of those who have goals, in percent.
    pub progress: Option<Decimal>,
}

pub async fn goal_completion(
    ports: &impl Ports,
    tenant: &Tenant,
    audience: &Audience,
    cycle: &Cycle,
) -> laravel::Result<Vec<GoalRow>> {
    let scope = TenantScope::of(tenant);
    let mut goals: HashMap<u64, Vec<Goal>> = HashMap::new();
    for goal in ports.goals().of_cycle(scope, cycle.id).await? {
        if let Some(employee) = goal.employee_id {
            goals.entry(employee).or_default().push(goal);
        }
    }
    let mut rows: BTreeMap<Option<String>, (GoalRow, Vec<Decimal>)> = BTreeMap::new();
    for one in manage_participants::current(ports, tenant, cycle).await? {
        if !audience.includes(one.employee_id) {
            continue;
        }
        let (row, achieved) = rows.entry(one.department.clone()).or_default();
        row.department = one.department;
        row.participants += 1;
        row.approved += u32::from(one.plan.status == PlanStatus::Approved);
        if let Some(theirs) = goals.get(&one.employee_id) {
            row.with_goals += 1;
            achieved.push(progress(cycle, theirs));
        }
    }

    Ok(rows
        .into_values()
        .map(|(row, achieved)| GoalRow {
            progress: mean_of(achieved.into_iter()),
            ..row
        })
        .collect())
}

#[derive(Clone, Debug, Default)]
pub struct ReviewRow {
    pub department: Option<String>,
    pub participants: u32,
    pub self_asked: u32,
    pub self_sent: u32,
    pub manager_asked: u32,
    pub manager_sent: u32,
    pub acknowledged: u32,
}

/// Who has reviewed: the self and manager reviews, which carry names.
pub async fn review_completion(
    ports: &impl Ports,
    tenant: &Tenant,
    audience: &Audience,
    cycle: &Cycle,
) -> laravel::Result<Vec<ReviewRow>> {
    let scope = TenantScope::of(tenant);
    let completion = run_reviews::completion(ports, scope, cycle).await?;
    let acknowledged: Vec<u64> = ports
        .results()
        .results(scope, cycle.id)
        .await?
        .into_iter()
        .filter(|one| one.acknowledged_on.is_some())
        .map(|one| one.employee_id)
        .collect();
    let mut rows: BTreeMap<Option<String>, ReviewRow> = BTreeMap::new();
    for one in manage_participants::current(ports, tenant, cycle).await? {
        if !audience.includes(one.employee_id) {
            continue;
        }
        let row = rows.entry(one.department.clone()).or_default();
        row.department = one.department;
        row.participants += 1;
        row.acknowledged += u32::from(acknowledged.contains(&one.employee_id));
        let Some(counted) = completion.get(&one.employee_id) else {
            continue;
        };
        row.self_asked += u32::from(counted.own.is_some());
        row.self_sent += u32::from(counted.own == Some(true));
        row.manager_asked += u32::from(counted.manager.is_some());
        row.manager_sent += u32::from(counted.manager == Some(true));
    }

    Ok(rows.into_values().collect())
}

#[derive(Clone, Copy, Debug)]
pub struct ResponseRow {
    pub relation: Relation,
    pub asked: u32,
    pub sent: u32,
    /// In percent; `None` when nobody was asked.
    pub rate: Option<Decimal>,
}

/// How many of those asked have answered, by relation across the cycle: counts only, and only for
/// whoever keeps performance.
pub async fn response_rates(
    ports: &impl Ports,
    scope: TenantScope,
    cycle: &Cycle,
) -> laravel::Result<Vec<ResponseRow>> {
    let mut totals = [(0u32, 0u32); 4];
    for counted in run_reviews::completion(ports, scope, cycle).await?.values() {
        for (place, one) in [counted.own, counted.manager].into_iter().enumerate() {
            if let Some(sent) = one {
                totals[place].0 += u32::from(sent);
                totals[place].1 += 1;
            }
        }
        for (place, (sent, asked)) in [(2, counted.peers), (3, counted.subordinates)] {
            totals[place].0 += sent;
            totals[place].1 += asked;
        }
    }

    Ok(
        [Relation::Own, Relation::Manager, Relation::Peer, Relation::Subordinate]
            .into_iter()
            .zip(totals)
            .map(|(relation, (sent, asked))| ResponseRow {
                relation,
                asked,
                sent,
                rate: (asked > 0).then(|| Decimal::ratio(i128::from(sent) * 1_000_000, i128::from(asked))),
            })
            .collect(),
    )
}

#[derive(Clone, Debug, Default)]
pub struct DistributionRow {
    pub department: Option<String>,
    pub scored: u32,
    pub unscored: u32,
    pub average_raw: Option<Decimal>,
    pub average_final: Option<Decimal>,
    pub low: u32,
    pub medium: u32,
    pub high: u32,
}

/// The spread of the scores of each department, for comparison; no curve is forced.
pub fn distribution(results: &[ResultRecord]) -> Vec<DistributionRow> {
    let mut departments: BTreeMap<Option<&str>, Vec<&ResultRecord>> = BTreeMap::new();
    for one in results {
        departments.entry(one.department.as_deref()).or_default().push(one);
    }

    departments
        .into_iter()
        .map(|(department, theirs)| {
            let band = |level: Level| {
                let found = theirs
                    .iter()
                    .filter_map(|one| one.final_score())
                    .filter(|score| policies::performance_band(*score) == level)
                    .count();
                u32::try_from(found).unwrap_or(u32::MAX)
            };
            let scored = theirs.iter().filter(|one| one.final_score().is_some()).count();

            DistributionRow {
                department: department.map(str::to_owned),
                scored: u32::try_from(scored).unwrap_or(u32::MAX),
                unscored: u32::try_from(theirs.len() - scored).unwrap_or(u32::MAX),
                average_raw: mean_of(theirs.iter().filter_map(|one| one.raw)),
                average_final: mean_of(theirs.iter().filter_map(|one| one.final_score())),
                low: band(Level::Low),
                medium: band(Level::Medium),
                high: band(Level::High),
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct GapRow {
    pub manager_employee_id: u64,
    /// How many reports this figure is made of.
    pub rated: u32,
    /// The mean of what they gave as the manager, from 1 to 5.
    pub average: Decimal,
    /// How far that is from what managers gave on average, in ten-thousandths.
    pub from_company: i64,
    /// The mean of what people gave themselves, less what this manager gave them, where both exist.
    pub self_gap: Option<i64>,
}

fn group_score(result: &ResultRecord, group: Group) -> Option<Decimal> {
    result
        .sheet
        .groups
        .iter()
        .find(|one| one.group == group)
        .and_then(|one| one.score)
}

/// How generous each manager is beside the others, from the answers that carry names.
pub async fn rater_gaps(
    ports: &impl Ports,
    scope: TenantScope,
    cycle: &Cycle,
    results: &[ResultRecord],
) -> laravel::Result<Vec<GapRow>> {
    let raters: HashMap<u64, u64> = ports
        .reviews()
        .assignments(scope, cycle.id)
        .await?
        .into_iter()
        .filter(|one| one.relation == Relation::Manager && one.submitted)
        .map(|one| (one.subject_employee_id, one.reviewer_employee_id))
        .collect();
    let mut given: BTreeMap<u64, Vec<(Decimal, Option<Decimal>)>> = BTreeMap::new();
    for one in results {
        if let (Some(manager), Some(score)) = (raters.get(&one.employee_id), group_score(one, Group::Manager)) {
            given
                .entry(*manager)
                .or_default()
                .push((score, group_score(one, Group::Own)));
        }
    }
    let company = mean_of(given.values().flatten().map(|(score, _)| *score)).unwrap_or(Decimal::ZERO);

    Ok(given
        .into_iter()
        .filter_map(|(manager_employee_id, theirs)| {
            let average = mean_of(theirs.iter().map(|(score, _)| *score))?;
            let gaps: Vec<i64> = theirs
                .iter()
                .filter_map(|(score, own)| own.map(|own| own.raw() - score.raw()))
                .collect();
            let self_gap = i64::try_from(gaps.len())
                .ok()
                .filter(|count| *count > 0)
                .map(|count| gaps.iter().sum::<i64>() / count);

            Some(GapRow {
                manager_employee_id,
                rated: u32::try_from(theirs.len()).unwrap_or(u32::MAX),
                average,
                from_company: average.raw() - company.raw(),
                self_gap,
            })
        })
        .collect())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionRow {
    pub owner_employee_id: u64,
    pub open: u32,
    pub overdue: u32,
    /// How many days the oldest open one has waited.
    pub oldest_open_days: Option<u32>,
    pub done: u32,
    pub done_late: u32,
}

/// How long action items wait, per owner: counts and days, never what they say.
pub async fn action_ageing(
    ports: &impl Ports,
    scope: TenantScope,
    audience: &Audience,
) -> laravel::Result<Vec<ActionRow>> {
    let today = tenancy::today();
    let mut rows: BTreeMap<u64, ActionRow> = BTreeMap::new();
    for item in manage_action_items::ages(ports, scope).await? {
        if !audience.includes(item.owner_employee_id) || item.status == ActionStatus::Cancelled {
            continue;
        }
        let row = rows.entry(item.owner_employee_id).or_default();
        row.owner_employee_id = item.owner_employee_id;
        if item.status == ActionStatus::Done {
            row.done += 1;
            row.done_late += u32::from(item.done_on.is_some_and(|done| done > item.due_on));
        } else {
            row.open += 1;
            row.overdue += u32::from(item.due_on < today);
            let waited = item.created_on.until(today).map_or(0, |span| span.get_days());
            let waited = u32::try_from(waited).unwrap_or(0);
            row.oldest_open_days = Some(row.oldest_open_days.map_or(waited, |oldest| oldest.max(waited)));
        }
    }

    Ok(rows.into_values().collect())
}

/// Keeps that a report was downloaded.
pub async fn exported(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    audience: &Audience,
    section: &str,
    cycle_id: Option<u64>,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action: AuditAction::ReportExported,
        subject: cycle_id.map_or_else(|| "performance".to_owned(), |id| format!("performance_cycle:{id}")),
        meta: json!({
            "section": section,
            "cycle_id": cycle_id,
            "scope": if audience.company { "company" } else { "team" },
        }),
    };

    ports.journal().audit(tenant, Some(user), entry).await
}
