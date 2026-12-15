//! What waits, who holds it, and how long answers took.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use super::run_approvals::{SYSTEM, people};
use crate::domains::approvals::application::ports::Ports;
use crate::domains::approvals::domain::repositories::ApprovalRepository;
use crate::domains::approvals::domain::{Pool, Request, State, Subject};
use crate::domains::organization::Person;
use crate::shared::tenancy::TenantScope;

/// How far back answered requests are read.
pub const DAYS: i64 = 90;
/// Lines shown in each list.
const SHOWN: usize = 20;

#[derive(Serialize)]
pub struct Report {
    pub pending: usize,
    /// Waiting under a day, under three, under seven, and longer.
    pub ages: [usize; 4],
    pub queues: Vec<Queue>,
    /// Turns that fell to HR, for want of a manager who can answer.
    pub unowned: Vec<Asked>,
    pub delegated: Vec<Delegated>,
    pub rejections: Vec<Rejection>,
    pub speed: Vec<Speed>,
}

#[derive(Serialize)]
pub struct Queue {
    /// A person's name or Finance; none is HR.
    pub approver: Option<String>,
    pub waiting: usize,
    pub overdue: usize,
    pub oldest_days: i64,
}

#[derive(Serialize)]
pub struct Asked {
    pub title: String,
    pub who: String,
    pub asked_at: Timestamp,
}

#[derive(Serialize)]
pub struct Delegated {
    pub title: String,
    pub who: String,
    pub approver: String,
    pub standing_in_for: String,
}

#[derive(Serialize)]
pub struct Rejection {
    pub title: String,
    pub who: String,
    pub note: Option<String>,
    pub at: Option<Timestamp>,
}

/// Answers under one saving of a rule.
#[derive(Serialize)]
pub struct Speed {
    pub subject: Subject,
    pub version: u32,
    pub decided: usize,
    /// From asking to the last answer.
    pub average_hours: f64,
}

/// Only the kinds of request in `manages`.
pub async fn run(ports: &impl Ports, scope: TenantScope, manages: &[Subject]) -> laravel::Result<Report> {
    let now = laravel::now().timestamp();
    let people = people(ports, scope).await?;
    let by_id: HashMap<u64, &Person> = people.iter().map(|person| (person.id, person)).collect();
    let name = |id: u64| by_id.get(&id).map(|person| person.name.clone()).unwrap_or_default();
    let kept = |requests: Vec<Request>| -> Vec<Request> {
        requests
            .into_iter()
            .filter(|request| manages.contains(&request.subject))
            .collect()
    };
    let pending = kept(ports.requests().pending(scope).await?);
    let from = now.checked_sub((DAYS * 24).hours())?;
    let recent = kept(ports.requests().since(scope, from).await?);

    let mut ages = [0; 4];
    let mut queues: BTreeMap<(Option<Pool>, Option<u64>), Queue> = BTreeMap::new();
    let mut unowned = Vec::new();
    for request in &pending {
        let Some(turn) = request.current() else { continue };
        let days = (now.as_second() - request.created_at.as_second()).max(0) / 86_400;
        ages[match days {
            0 => 0,
            1..=2 => 1,
            3..=6 => 2,
            _ => 3,
        }] += 1;
        let holder = turn.approver_id.filter(|id| {
            by_id
                .get(id)
                .is_some_and(|person| person.user_id.is_some() && !person.has_left)
        });
        if holder.is_none() && turn.pool.is_none() {
            unowned.push(Asked {
                title: request.title.clone(),
                who: name(request.employee_id),
                asked_at: request.created_at,
            });
        }
        let finance = turn.pool.filter(|pool| *pool == Pool::Finance);
        let queue = queues.entry((finance, holder)).or_insert_with(|| Queue {
            approver: finance.map(|_| "Finance".to_owned()).or_else(|| holder.map(name)),
            waiting: 0,
            overdue: 0,
            oldest_days: 0,
        });
        queue.waiting += 1;
        queue.overdue += usize::from(turn.due_at.is_some_and(|due| due <= now));
        queue.oldest_days = queue.oldest_days.max(days);
    }
    let mut queues: Vec<Queue> = queues.into_values().collect();
    queues.sort_by_key(|one| Reverse(one.waiting));
    unowned.truncate(SHOWN);

    let mut delegated = Vec::new();
    let mut rejections = Vec::new();
    let mut speed: BTreeMap<(&str, u32), (Subject, usize, i64)> = BTreeMap::new();
    for request in recent.iter().rev() {
        for step in request.steps.iter().filter(|step| step.approved.is_some()) {
            if let (Some(approver), Some(manager)) = (step.approver_id, step.standing_in_for)
                && step.decided_by_sub.as_deref() != Some(SYSTEM)
            {
                delegated.push(Delegated {
                    title: request.title.clone(),
                    who: name(request.employee_id),
                    approver: name(approver),
                    standing_in_for: name(manager),
                });
            }
            if step.approved == Some(false) {
                rejections.push(Rejection {
                    title: request.title.clone(),
                    who: name(request.employee_id),
                    note: step.note.clone(),
                    at: step.decided_at,
                });
            }
        }
        if !matches!(request.state, State::Approved | State::Rejected) {
            continue;
        }
        if let Some(answered) = request.steps.iter().filter_map(|step| step.decided_at).max() {
            let (_, decided, seconds) = speed
                .entry((request.subject.as_str(), request.terms.version))
                .or_insert((request.subject, 0, 0));
            *decided += 1;
            *seconds += answered.as_second() - request.created_at.as_second();
        }
    }
    delegated.truncate(SHOWN);
    rejections.truncate(SHOWN);

    Ok(Report {
        pending: pending.len(),
        ages,
        queues,
        unowned,
        delegated,
        rejections,
        speed: speed
            .into_iter()
            .map(|((_, version), (subject, decided, seconds))| Speed {
                subject,
                version,
                decided,
                average_hours: (seconds as f64 / decided as f64 / 360.0).round() / 10.0,
            })
            .collect(),
    })
}
