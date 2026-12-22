//! What performance gives those who count the workforce: where each person's goals and reviews stand
//! in the cycles that were run, and the scores of the cycles that were published. A score is read from
//! what the committee settled and publication fixed, through `approved_results`, so that none is given
//! before then, not to a manager and not to the person themselves. What was written in a review, or
//! said of a goal, is not here. Who reads them is told by `branch_access`, as for every list of people.

use std::collections::HashMap;

use laravel::time::civil::Date;

use super::manage_participants::people;
use super::{publish_results, run_reviews};
use crate::domains::organization::Person;
use crate::domains::performance::application::ports::Ports;
use crate::domains::performance::domain::repositories::{CycleRepository, GoalRepository};
use crate::domains::performance::domain::{Cycle, CycleStatus, Decimal, policies};
use crate::shared::tenancy::{TenantScope, branch_access};

/// Who a row is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
}

/// The cycle a row is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Of {
    pub cycle_id: u64,
    pub cycle: String,
    pub starts_on: Date,
    pub ends_on: Date,
}

/// One person's goals in one cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalRow {
    pub who: Who,
    pub of: Of,
    /// `draft`, `submitted`, `approved` or `returned`.
    pub plan_status: &'static str,
    pub goals: u32,
    /// Goals whose measures reach the target, under the cycle's cap.
    pub achieved: u32,
}

/// The reviews asked about one person in one cycle, counted and not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewRow {
    pub who: Who,
    pub of: Of,
    pub assigned: u32,
    pub sent: u32,
}

/// One person's score in one published cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultRow {
    pub who: Who,
    pub of: Of,
    /// The final score on its scale, in hundredths.
    pub score_hundredths: i64,
    pub box_number: Option<u8>,
    /// One more each time the committee changed it before publishing.
    pub version: u32,
}

fn about(person: &Person) -> Who {
    Who {
        employee_id: person.id,
        number: person.number.clone(),
        name: person.name.clone(),
        department: person.department.clone(),
        branch_id: person.branch_id,
        branch: person.branch.clone(),
    }
}

fn of(cycle: &Cycle) -> Of {
    Of {
        cycle_id: cycle.id,
        cycle: cycle.details.name.clone(),
        starts_on: cycle.details.starts_on,
        ends_on: cycle.details.ends_on,
    }
}

/// The cycles that began and run, or ran, within `from` to `to`, at least in part.
async fn cycles(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<Cycle>> {
    Ok(ports
        .cycles()
        .list(scope)
        .await?
        .into_iter()
        .filter(|cycle| cycle.status != CycleStatus::Draft)
        .filter(|cycle| cycle.details.starts_on <= to && cycle.details.ends_on >= from)
        .collect())
}

/// Those the request may see, by employee.
async fn seen(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Person>> {
    Ok(people(ports, scope)
        .await?
        .into_iter()
        .filter(|(id, _)| branch_access::sees(*id))
        .collect())
}

pub async fn goals(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<GoalRow>> {
    let known = seen(ports, scope).await?;
    let mut rows = Vec::new();
    for cycle in cycles(ports, scope, from, to).await? {
        let cap = Decimal::whole(i64::from(cycle.details.settings.achievement_cap));
        let mut theirs: HashMap<u64, Vec<bool>> = HashMap::new();
        for goal in ports.goals().of_cycle(scope, cycle.id).await? {
            if let Some(employee) = goal.employee_id {
                theirs
                    .entry(employee)
                    .or_default()
                    .push(policies::goal_achievement(&goal.measures, cap) >= Decimal::HUNDRED);
            }
        }
        for one in ports.cycles().participants(scope, cycle.id).await? {
            let Some(person) = known.get(&one.employee_id) else {
                continue;
            };
            let goals = theirs.get(&one.employee_id).map_or(&[][..], Vec::as_slice);
            rows.push(GoalRow {
                who: about(person),
                of: of(&cycle),
                plan_status: one.plan.status.as_str(),
                goals: u32::try_from(goals.len()).unwrap_or(u32::MAX),
                achieved: u32::try_from(goals.iter().filter(|done| **done).count()).unwrap_or(u32::MAX),
            });
        }
    }

    Ok(rows)
}

pub async fn reviews(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<ReviewRow>> {
    let known = seen(ports, scope).await?;
    let mut rows = Vec::new();
    for cycle in cycles(ports, scope, from, to).await? {
        for (employee, counted) in run_reviews::completion(ports, scope, &cycle).await? {
            let Some(person) = known.get(&employee) else {
                continue;
            };
            let one = |asked: Option<bool>| (u32::from(asked.is_some()), u32::from(asked == Some(true)));
            let (own, manager) = (one(counted.own), one(counted.manager));
            rows.push(ReviewRow {
                who: about(person),
                of: of(&cycle),
                assigned: own.0 + manager.0 + counted.peers.1 + counted.subordinates.1,
                sent: own.1 + manager.1 + counted.peers.0 + counted.subordinates.0,
            });
        }
    }

    Ok(rows)
}

pub async fn results(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<ResultRow>> {
    let known = seen(ports, scope).await?;
    let mut rows = Vec::new();
    for cycle in cycles(ports, scope, from, to).await? {
        for result in publish_results::approved(ports, scope, cycle.id).await? {
            let Some(person) = known.get(&result.employee_id) else {
                continue;
            };
            rows.push(ResultRow {
                who: about(person),
                of: of(&cycle),
                score_hundredths: result.score.raw() / 100,
                box_number: result.box_number,
                version: result.version,
            });
        }
    }

    Ok(rows)
}
