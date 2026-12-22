//! The leave that those who count the workforce are given: what each person who works here has left
//! of each kind, and the requests of a period. A request carries who asked, of what kind, for which
//! days and how it stands; what was said in it and what was attached to it do not leave leave. Who
//! reads them is told by `branch_access`, as for every list of people.

use std::collections::HashMap;

use laravel::time::civil::Date;

use crate::domains::leave::application::ports::Ports;
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{Days, EntryKind, LeaveStatus};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::tenancy;
use crate::shared::tenancy::{TenantScope, branch_access};

/// What one person has of one kind of leave, in halves of a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BalanceRow {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    pub leave_type: String,
    pub balance_halves: i64,
    /// What did not survive its year, in all.
    pub expired_halves: i64,
}

/// One request, in halves of a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRow {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    pub leave_type: String,
    /// `pending`, `approved`, `rejected`, or `cancelled`.
    pub status: &'static str,
    pub starts_on: Date,
    pub ends_on: Date,
    /// Working days, as counted when it was asked.
    pub days_halves: i64,
    pub paid: bool,
    pub requested_on: Date,
}

/// At work on the day: started, and either still here or leaving on a later day. Someone gone with
/// no day on record is at work on none, as the leave report has it.
fn employed_on(person: &Person, day: Date) -> bool {
    person.joined_on.is_none_or(|joined| joined <= day)
        && (!person.has_left || person.left_on.is_some_and(|left| left > day))
}

async fn people(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Person>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| branch_access::sees(person.id))
        .map(|person| (person.id, person))
        .collect())
}

async fn kinds(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, String>> {
    Ok(ports
        .leave()
        .types(scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one.details.name))
        .collect())
}

/// What the ledger leaves each person who is at work on `as_of`, of each kind they have a movement
/// in, counting what took effect by that day.
pub async fn balances(ports: &impl Ports, scope: TenantScope, as_of: Date) -> laravel::Result<Vec<BalanceRow>> {
    let people = people(ports, scope).await?;
    let kinds = kinds(ports, scope).await?;
    let mut sums: HashMap<(u64, u64), (Days, Days)> = HashMap::new();
    for entry in ports.leave().ledger(scope, None).await? {
        if entry.effective_on > as_of
            || !people
                .get(&entry.employee_id)
                .is_some_and(|one| employed_on(one, as_of))
        {
            continue;
        }
        let (balance, expired) = sums.entry((entry.employee_id, entry.leave_type_id)).or_default();
        *balance += entry.days;
        if entry.kind == EntryKind::Expiry {
            *expired += -entry.days;
        }
    }
    let mut rows: Vec<BalanceRow> = sums
        .into_iter()
        .filter_map(|((employee_id, type_id), (balance, expired))| {
            let person = people.get(&employee_id)?;

            Some(BalanceRow {
                employee_id,
                number: person.number.clone(),
                name: person.name.clone(),
                department: person.department.clone(),
                branch_id: person.branch_id,
                branch: person.branch.clone(),
                leave_type: kinds.get(&type_id).cloned().unwrap_or_default(),
                balance_halves: balance.in_halves(),
                expired_halves: expired.in_halves(),
            })
        })
        .collect();
    rows.sort_by(|one, other| (&one.number, &one.leave_type).cmp(&(&other.number, &other.leave_type)));

    Ok(rows)
}

/// The requests with a day from `from` to `to`, both included, of those the request may see, by first
/// day.
pub async fn requests(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<RequestRow>> {
    let people = people(ports, scope).await?;
    let kinds = kinds(ports, scope).await?;
    let mut rows: Vec<RequestRow> = ports
        .leave()
        .requests_between(scope, from, to)
        .await?
        .into_iter()
        .filter_map(|request| {
            let person = people.get(&request.employee_id)?;

            Some(RequestRow {
                employee_id: person.id,
                number: person.number.clone(),
                name: person.name.clone(),
                department: person.department.clone(),
                branch_id: person.branch_id,
                branch: person.branch.clone(),
                leave_type: kinds.get(&request.leave_type_id).cloned().unwrap_or_default(),
                status: status_word(request.status),
                starts_on: request.starts_on,
                ends_on: request.ends_on,
                days_halves: request.days.in_halves(),
                paid: request.paid,
                requested_on: tenancy::date_of(request.created_at),
            })
        })
        .collect();
    rows.sort_by(|one, other| (one.starts_on, &one.number).cmp(&(other.starts_on, &other.number)));

    Ok(rows)
}

const fn status_word(status: LeaveStatus) -> &'static str {
    match status {
        LeaveStatus::Pending => "pending",
        LeaveStatus::Approved => "approved",
        LeaveStatus::Rejected => "rejected",
        LeaveStatus::Cancelled => "cancelled",
    }
}
