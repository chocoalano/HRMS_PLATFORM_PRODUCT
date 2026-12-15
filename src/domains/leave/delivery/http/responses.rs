//! What the leave pages are given.

use serde::Serialize;

use crate::domains::approvals::{ProgressView, Request};
use crate::domains::leave::request_leave::{Balance, Listed};
use crate::domains::leave::team_calendar::{Day, Member, Relation};
use crate::domains::leave::{Accrual, CollectiveDay, Days, LeaveRequest, LeaveStatus, LeaveType, Portion};

#[derive(Serialize)]
pub struct TypeView {
    pub id: u64,
    pub name: String,
    pub paid: bool,
    pub has_balance: bool,
    pub half_day: bool,
    pub max_days: Option<u16>,
    pub default_days: u16,
    pub accrual: Accrual,
    pub carry_max: Option<u16>,
    pub carry_expiry_month: Option<u8>,
    pub min_service_months: u16,
    pub needs_attachment: bool,
    pub employment_types: Vec<String>,
}

impl From<LeaveType> for TypeView {
    fn from(kind: LeaveType) -> Self {
        let details = kind.details;

        Self {
            id: kind.id,
            name: details.name,
            paid: details.paid,
            has_balance: details.has_balance,
            half_day: details.half_day,
            max_days: details.max_days,
            default_days: details.default_days,
            accrual: details.accrual,
            carry_max: details.carry_max,
            carry_expiry_month: details.carry_expiry_month,
            min_service_months: details.min_service_months,
            needs_attachment: details.needs_attachment,
            employment_types: details.employment_types,
        }
    }
}

#[derive(Serialize)]
pub struct BalanceView {
    pub leave_type_id: u64,
    pub name: String,
    pub balance: Days,
    pub pending: Days,
    pub available: Days,
    pub expiring: Option<Expiring>,
}

#[derive(Serialize)]
pub struct Expiring {
    pub days: Days,
    pub on: String,
}

impl From<Balance> for BalanceView {
    fn from(one: Balance) -> Self {
        Self {
            leave_type_id: one.leave_type.id,
            name: one.leave_type.details.name,
            balance: one.balance,
            pending: one.pending,
            available: one.available,
            expiring: one.expiring.map(|(days, on)| Expiring {
                days,
                on: on.to_string(),
            }),
        }
    }
}

#[derive(Serialize)]
pub struct RequestView {
    pub id: u64,
    pub leave_type_id: u64,
    pub type_name: String,
    pub starts_on: String,
    pub ends_on: String,
    pub days: Days,
    pub portion: Option<Portion>,
    pub reason: String,
    pub status: LeaveStatus,
    pub attachment: Option<String>,
    pub progress: Option<ProgressView>,
}

impl RequestView {
    pub fn of(request: LeaveRequest, type_name: String, approvals: &[Request]) -> Self {
        Self {
            progress: approvals
                .iter()
                .find(|one| one.subject_id == request.id)
                .map(ProgressView::from),
            id: request.id,
            leave_type_id: request.leave_type_id,
            type_name,
            starts_on: request.starts_on.to_string(),
            ends_on: request.ends_on.to_string(),
            days: request.days,
            portion: request.portion,
            reason: request.reason,
            status: request.status,
            attachment: request.attachment_name,
        }
    }
}

/// A request in HR's book, with who it is.
#[derive(Serialize)]
pub struct BookView {
    pub id: u64,
    pub who: String,
    pub type_name: String,
    pub starts_on: String,
    pub ends_on: String,
    pub days: Days,
    pub portion: Option<Portion>,
    pub reason: String,
    pub status: LeaveStatus,
}

impl From<Listed> for BookView {
    fn from(one: Listed) -> Self {
        Self {
            id: one.request.id,
            who: one.who,
            type_name: one.type_name,
            starts_on: one.request.starts_on.to_string(),
            ends_on: one.request.ends_on.to_string(),
            days: one.request.days,
            portion: one.request.portion,
            reason: one.request.reason,
            status: one.request.status,
        }
    }
}

/// A collective day, as HR keeps it.
#[derive(Serialize)]
pub struct CollectiveView {
    pub id: u64,
    pub day: String,
    pub name: String,
    pub leave_type_id: Option<u64>,
    pub working: usize,
}

impl From<CollectiveDay> for CollectiveView {
    fn from(one: CollectiveDay) -> Self {
        Self {
            id: one.id,
            day: one.day.to_string(),
            name: one.name,
            leave_type_id: one.leave_type_id,
            working: one.working_ids.len(),
        }
    }
}

/// A collective day, as one person is told of it.
#[derive(Serialize)]
pub struct MyCollectiveView {
    pub day: String,
    pub name: String,
    /// They are one of those who work it.
    pub working: bool,
}

#[derive(Serialize)]
pub struct DayView {
    pub date: String,
    pub off: bool,
    pub holiday: Option<String>,
    pub collective: Option<String>,
}

impl From<Day> for DayView {
    fn from(one: Day) -> Self {
        Self {
            date: one.date.to_string(),
            off: one.off,
            holiday: one.holiday,
            collective: one.collective,
        }
    }
}

#[derive(Serialize)]
pub struct AwayView {
    pub date: String,
    pub label: String,
    pub portion: Option<Portion>,
    pub pending: bool,
}

#[derive(Serialize)]
pub struct MemberView {
    pub id: u64,
    pub name: String,
    pub department: Option<String>,
    pub relation: &'static str,
    pub away: Vec<AwayView>,
}

impl From<Member> for MemberView {
    fn from(one: Member) -> Self {
        Self {
            id: one.person.id,
            name: one.person.name,
            department: one.person.department,
            relation: match one.relation {
                Relation::Own => "self",
                Relation::Manager => "manager",
                Relation::Peer => "peer",
                Relation::Report => "report",
                Relation::Other => "other",
            },
            away: one
                .away
                .into_iter()
                .map(|away| AwayView {
                    date: away.day.to_string(),
                    label: away.label,
                    portion: away.portion,
                    pending: away.pending,
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct PersonView {
    pub id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    /// Days left, by type.
    pub balances: Vec<(u64, Days)>,
}
