//! Leave read back: what is left and what was lost, what was taken, and what still waits.

use std::collections::{BTreeMap, HashMap};

use laravel::time::civil::date;
use serde::Serialize;

use crate::domains::leave::application::ports::Ports;
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{Days, EntryKind, LeaveStatus};
use crate::domains::organization::{People as _, Ports as _};
use crate::shared::tenancy;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access;

#[derive(Debug, Serialize)]
pub struct Balance {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub balance: Days,
    /// Days that did not survive their year, in all.
    pub expired: Days,
}

/// What approved leave of one kind took this year.
#[derive(Debug, Serialize)]
pub struct Used {
    #[serde(rename = "type")]
    pub kind: String,
    pub days: Days,
    pub requests: u32,
}

#[derive(Debug, Serialize)]
pub struct Waiting {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub starts_on: String,
    pub waited_days: i32,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub year: i16,
    pub balances: Vec<Balance>,
    pub used: Vec<Used>,
    /// The longest waiting first.
    pub waiting: Vec<Waiting>,
}

pub async fn run(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Report> {
    let now = tenancy::today();
    let names: HashMap<u64, (String, bool)> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| branch_access::sees(person.id))
        .map(|person| {
            let here = person.here();
            (person.id, (person.name, here))
        })
        .collect();
    let types: HashMap<u64, String> = ports
        .leave()
        .types(scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one.details.name))
        .collect();
    let kind = |id: u64| types.get(&id).cloned().unwrap_or_default();

    let mut sums: HashMap<(u64, u64), (Days, Days)> = HashMap::new();
    for entry in ports.leave().ledger(scope, None).await? {
        let (balance, expired) = sums.entry((entry.employee_id, entry.leave_type_id)).or_default();
        *balance += entry.days;
        if entry.kind == EntryKind::Expiry {
            *expired += -entry.days;
        }
    }
    let mut balances: Vec<Balance> = sums
        .into_iter()
        .filter_map(|((employee_id, type_id), (balance, expired))| {
            let (name, here) = names.get(&employee_id)?;

            here.then(|| Balance {
                name: name.clone(),
                kind: kind(type_id),
                balance,
                expired,
            })
        })
        .collect();
    balances.sort_by(|one, other| (&one.name, &one.kind).cmp(&(&other.name, &other.kind)));

    // Wide enough for anything still waiting, however long ago it was to start.
    let around = ports
        .leave()
        .requests_between(scope, date(now.year() - 1, 1, 1), date(now.year() + 1, 12, 31))
        .await?;
    let mut taken: BTreeMap<String, (Days, u32)> = BTreeMap::new();
    let mut waiting = Vec::new();
    for request in around {
        let Some((name, _)) = names.get(&request.employee_id) else {
            continue;
        };
        match request.status {
            LeaveStatus::Approved if request.starts_on.year() == now.year() => {
                let (days, requests) = taken.entry(kind(request.leave_type_id)).or_default();
                *days += request.days;
                *requests += 1;
            }
            LeaveStatus::Pending => {
                let asked = tenancy::date_of(request.created_at);
                waiting.push(Waiting {
                    name: name.clone(),
                    kind: kind(request.leave_type_id),
                    starts_on: request.starts_on.to_string(),
                    waited_days: asked.until(now)?.get_days().max(0),
                });
            }
            _ => {}
        }
    }
    waiting.sort_by(|one, other| (other.waited_days, &one.name).cmp(&(one.waited_days, &other.name)));

    Ok(Report {
        year: now.year(),
        balances,
        used: taken
            .into_iter()
            .map(|(kind, (days, requests))| Used { kind, days, requests })
            .collect(),
        waiting,
    })
}
