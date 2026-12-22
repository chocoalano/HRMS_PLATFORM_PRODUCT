//! The money of the periods that were locked, as those who count the workforce are given it: from the
//! snapshot that was locked, never from a simulation, and never from a period that was opened again
//! and is being composed anew. A period belongs to the month its window ends in. Who reads the people
//! of a period is told by `branch_access`, as for every list of people; base pay is not here, and the
//! lines are given as sums, not as lines.

use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::time::civil::Date;

use crate::domains::organization::{People as _, Person, Ports as _};
use crate::domains::payroll::application::ports::Ports;
use crate::domains::payroll::domain::repositories::CutoffRepository;
use crate::domains::payroll::domain::{Component, Cutoff, Line, Snapshot, SnapshotState};
use crate::shared::tenancy::{TenantScope, branch_access};

/// What a locked period came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeriodRow {
    /// `YYYY-MM`.
    pub period: String,
    pub starts_on: Date,
    pub ends_on: Date,
    /// `locked`, `exported` or `acknowledged`.
    pub state: &'static str,
    /// How many times it was locked: one more each time it was opened again.
    pub version: u32,
    pub snapshot_id: u64,
    pub rule_version: String,
    pub employees: u32,
    /// What was earned: pay, less unpaid leave, plus overtime, claims, THR and a tax the company bears
    /// as an allowance. Deductions are not taken out.
    pub gross: i64,
    /// What the snapshot pays, deductions taken out.
    pub net: i64,
    pub overtime: i64,
}

/// What a locked period came to for one person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonRow {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    pub period: String,
    pub ends_on: Date,
    pub version: u32,
    pub snapshot_id: u64,
    pub gross: i64,
    pub net: i64,
    pub overtime: i64,
}

const fn is_earned(component: Component) -> bool {
    matches!(
        component,
        Component::BasePay
            | Component::UnpaidLeave
            | Component::Overtime
            | Component::Reimbursement
            | Component::Thr
            | Component::TaxAllowance
    )
}

/// A period that is fixed, with the snapshot it was fixed by, as of `to`.
async fn fixed(ports: &impl Ports, scope: TenantScope, to: Date) -> laravel::Result<Vec<(Cutoff, Snapshot)>> {
    let mut found = Vec::new();
    for cutoff in ports.cutoffs().cutoffs(scope).await? {
        if !cutoff.state.is_fixed() || cutoff.to > to {
            continue;
        }
        if let Some(snapshot) = ports.cutoffs().snapshot(scope, cutoff.id, SnapshotState::Final).await? {
            found.push((cutoff, snapshot));
        }
    }
    found.sort_by(|(one, _), (other, _)| one.period.cmp(&other.period));

    Ok(found)
}

/// The periods locked that end on or before `to`, whatever they paid and whoever they paid.
pub async fn periods(ports: &impl Ports, scope: TenantScope, to: Date) -> laravel::Result<Vec<PeriodRow>> {
    let mut rows = Vec::new();
    for (cutoff, snapshot) in fixed(ports, scope, to).await? {
        let lines = ports.cutoffs().lines(scope, snapshot.id).await?;

        rows.push(PeriodRow {
            period: cutoff.period,
            starts_on: cutoff.from,
            ends_on: cutoff.to,
            state: cutoff.state.as_str(),
            version: cutoff.version,
            snapshot_id: snapshot.id,
            rule_version: snapshot.rule_version,
            employees: u32::try_from(lines.iter().map(|line| line.employee_id).collect::<HashSet<_>>().len())
                .unwrap_or(u32::MAX),
            gross: lines
                .iter()
                .filter(|line| is_earned(line.component))
                .map(|line| line.amount)
                .sum(),
            net: lines.iter().map(|line| line.amount).sum(),
            overtime: lines
                .iter()
                .filter(|line| line.component == Component::Overtime)
                .map(|line| line.amount)
                .sum(),
        });
    }

    Ok(rows)
}

/// The people of the periods locked that end from `from` to `to`, those the request may see.
pub async fn people(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<PersonRow>> {
    let known: HashMap<u64, Person> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| branch_access::sees(person.id))
        .map(|person| (person.id, person))
        .collect();
    let mut rows = Vec::new();
    for (cutoff, snapshot) in fixed(ports, scope, to).await? {
        if cutoff.to < from {
            continue;
        }
        let mut sums: BTreeMap<u64, (i64, i64, i64)> = BTreeMap::new();
        for line in ports.cutoffs().lines(scope, snapshot.id).await? {
            if !known.contains_key(&line.employee_id) {
                continue;
            }
            let sum = sums.entry(line.employee_id).or_default();
            add(sum, &line);
        }
        for (employee_id, (gross, net, overtime)) in sums {
            let Some(person) = known.get(&employee_id) else {
                continue;
            };
            rows.push(PersonRow {
                employee_id,
                number: person.number.clone(),
                name: person.name.clone(),
                department: person.department.clone(),
                branch_id: person.branch_id,
                branch: person.branch.clone(),
                period: cutoff.period.clone(),
                ends_on: cutoff.to,
                version: cutoff.version,
                snapshot_id: snapshot.id,
                gross,
                net,
                overtime,
            });
        }
    }

    Ok(rows)
}

fn add(sum: &mut (i64, i64, i64), line: &Line) {
    if is_earned(line.component) {
        sum.0 += line.amount;
    }
    sum.1 += line.amount;
    if line.component == Component::Overtime {
        sum.2 += line.amount;
    }
}
