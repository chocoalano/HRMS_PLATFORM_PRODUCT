//! Who reports to whom on a given day, and who would approve what an employee asks for on it.

use std::collections::HashSet;

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::Person;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    /// The solid line: one at a time, and the one approvals follow.
    Primary,
    /// A dotted line, to a project or function.
    Matrix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Approval {
    Pending,
    Approved,
    Rejected,
}

#[derive(Clone, Debug)]
pub struct ReportingLine {
    pub id: u64,
    pub employee_id: u64,
    /// None says the employee has no manager from that day.
    pub manager_id: Option<u64>,
    pub kind: LineKind,
    pub effective_from: Date,
    /// The last day it holds. Before `effective_from` when another line took its place that day.
    pub effective_to: Option<Date>,
    pub reason: String,
    pub recorded_by_sub: String,
    pub approval: Approval,
    /// It starts inside a pay period, so pay is worked out by days.
    pub prorate: bool,
}

impl ReportingLine {
    pub fn holds_on(&self, day: Date) -> bool {
        self.approval == Approval::Approved
            && self.effective_from <= day
            && self.effective_to.is_none_or(|last| day <= last)
    }
}

/// A line as it is proposed.
#[derive(Clone, Debug)]
pub struct NewLine {
    pub employee_id: u64,
    pub manager_id: Option<u64>,
    pub kind: LineKind,
    pub effective_from: Date,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Delegation {
    pub id: u64,
    pub manager_id: u64,
    pub delegate_id: u64,
    pub starts_on: Date,
    pub ends_on: Date,
    pub reason: String,
    pub revoked: bool,
}

impl Delegation {
    pub fn holds_on(&self, day: Date) -> bool {
        !self.revoked && self.starts_on <= day && day <= self.ends_on
    }
}

#[derive(Clone, Debug)]
pub struct NewDelegation {
    pub manager_id: u64,
    pub delegate_id: u64,
    pub starts_on: Date,
    pub ends_on: Date,
    pub reason: String,
}

/// A pay period opens the day after payroll's cut-off, or on the first of the month when there is
/// none. A change from any other day splits a period.
pub fn prorates(effective: Date, cutoff: Option<u8>) -> bool {
    match cutoff {
        None => effective.day() != 1,
        Some(cutoff) => !effective
            .yesterday()
            .is_ok_and(|before| i16::from(before.day()) == i16::from(cutoff)),
    }
}

/// The employee's primary manager on the day.
pub fn manager_on(lines: &[ReportingLine], employee_id: u64, day: Date) -> Option<u64> {
    lines
        .iter()
        .filter(|line| line.employee_id == employee_id && line.kind == LineKind::Primary && line.holds_on(day))
        .max_by_key(|line| (line.effective_from, line.id))
        .and_then(|line| line.manager_id)
}

/// Who has this manager by an approved line, primary or matrix, on the day or after it.
pub fn reporting_to(lines: &[ReportingLine], manager_id: u64, day: Date) -> HashSet<u64> {
    lines
        .iter()
        .filter(|line| {
            line.approval == Approval::Approved
                && line.manager_id == Some(manager_id)
                && line
                    .effective_to
                    .is_none_or(|last| last >= day && last >= line.effective_from)
        })
        .map(|line| line.employee_id)
        .collect()
}

/// The day before the employee's next approved primary line after `from`, if there is one.
pub fn holds_until(lines: &[ReportingLine], employee_id: u64, from: Date) -> Option<Date> {
    lines
        .iter()
        .filter(|line| {
            line.employee_id == employee_id
                && line.kind == LineKind::Primary
                && line.approval == Approval::Approved
                && line.effective_from > from
        })
        .map(|line| line.effective_from)
        .min()
        .and_then(|next| next.yesterday().ok())
}

/// Whether making `manager_id` the primary manager from `from` would have the employee, on any day
/// the new line holds, somewhere above themselves.
pub fn would_cycle(lines: &[ReportingLine], employee_id: u64, manager_id: u64, from: Date) -> bool {
    if employee_id == manager_id {
        return true;
    }
    let until = holds_until(lines, employee_id, from);
    // Who reports to whom only changes on the days lines start or end.
    let changes = lines
        .iter()
        .filter(|line| line.approval == Approval::Approved && line.kind == LineKind::Primary)
        .flat_map(|line| {
            let ends = line.effective_to.and_then(|last| last.tomorrow().ok());
            [Some(line.effective_from), ends]
        })
        .flatten()
        .filter(|day| *day > from && until.is_none_or(|until| *day <= until));

    std::iter::once(from).chain(changes).any(|day| {
        let mut above = Some(manager_id);
        for _ in 0..=lines.len() {
            match above {
                Some(one) if one == employee_id => return true,
                Some(one) => above = manager_on(lines, one, day),
                None => return false,
            }
        }

        false
    })
}

/// How far up a route goes.
const LEVELS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteStep {
    /// Who approves.
    pub employee_id: u64,
    /// The manager whose place they take, when delegated.
    pub standing_in_for: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RouteProblem {
    NoManager,
    ManagerLeft,
    /// Who should approve has no account to do it with.
    NoAccount,
    Cycle,
}

/// Who would approve, as the structure stands on one day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub steps: Vec<RouteStep>,
    pub problems: Vec<RouteProblem>,
}

pub fn route(
    lines: &[ReportingLine],
    delegations: &[Delegation],
    people: &[Person],
    employee_id: u64,
    day: Date,
) -> Route {
    let here = |id: u64| people.iter().find(|person| person.id == id && !person.has_left);
    let mut route = Route::default();
    let mut seen = vec![employee_id];
    let mut below = employee_id;

    while route.steps.len() < LEVELS {
        let Some(manager) = manager_on(lines, below, day) else {
            if route.steps.is_empty() {
                route.problems.push(RouteProblem::NoManager);
            }
            break;
        };
        if seen.contains(&manager) {
            route.problems.push(RouteProblem::Cycle);
            break;
        }
        seen.push(manager);
        below = manager;

        let delegate = delegations
            .iter()
            .filter(|one| one.manager_id == manager && one.holds_on(day) && one.delegate_id != employee_id)
            .find_map(|one| here(one.delegate_id));
        let approver = match delegate.or_else(|| here(manager)) {
            Some(approver) => approver,
            None => {
                route.problems.push(RouteProblem::ManagerLeft);
                break;
            }
        };
        if approver.user_id.is_none() {
            route.problems.push(RouteProblem::NoAccount);
        }
        route.steps.push(RouteStep {
            employee_id: approver.id,
            standing_in_for: delegate.map(|_| manager),
        });
    }

    route
}
