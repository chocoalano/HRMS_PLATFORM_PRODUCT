//! Salaries, the cut-off, and the simulation of a period.

use std::collections::HashMap;

use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::organization::{People as _, Person, Ports as _};
use crate::domains::payroll::application::commands::SalaryCommand;
use crate::domains::payroll::application::ports::{Journal, Ports, Records};
use crate::domains::payroll::domain::repositories::{CutoffRepository, PayrollRepository};
use crate::domains::payroll::domain::{
    AuditAction, AuditEntry, Inputs, LATEST_CUTOFF, Pay, PayrollRefusal, Salary, Unpaid, compute, salary_on, window,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, PayrollRefusal>>;

pub async fn record_salary(ports: &impl Ports, tenant: &Tenant, actor: &User, salary: SalaryCommand) -> Done<()> {
    let scope = TenantScope::of(tenant);
    if !ports
        .organization()
        .people()
        .all(scope)
        .await?
        .iter()
        .any(|person| person.id == salary.employee_id)
    {
        return Ok(Err(PayrollRefusal::UnknownEmployee));
    }
    if salary.basic <= 0 {
        return Ok(Err(PayrollRefusal::NoWage));
    }

    laravel::db::transaction(async |_| {
        let kept = ports.payroll().add_salary(scope, &salary, &actor.sub).await?;
        let entry = AuditEntry {
            action: AuditAction::SalaryRecorded,
            subject: format!("employee:{}", kept.employee_id),
            meta: json!({
                "salary_id": kept.id,
                "effective_from": kept.effective_from.to_string(),
                "grade": kept.grade,
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn save_cutoff(ports: &impl Ports, tenant: &Tenant, actor: &User, day: Option<u8>) -> Done<()> {
    if day.is_some_and(|day| !(1..=LATEST_CUTOFF).contains(&day)) {
        return Ok(Err(PayrollRefusal::BadCutoff));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.payroll().save_cutoff_day(scope, day).await?;
        let entry = AuditEntry {
            action: AuditAction::SettingsSaved,
            subject: "payroll_settings".to_owned(),
            meta: json!({ "cutoff_day": day }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Everyone still employed, with the salary in force today or else the next one.
pub async fn salaries(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<(Person, Option<Salary>)>> {
    let today = tenancy::today();
    let mut held = by_employee(ports.payroll().salaries(scope).await?);

    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| !person.has_left)
        .map(|person| {
            let theirs = held.remove(&person.id).unwrap_or_default();
            let current = salary_on(&theirs, today)
                .or_else(|| theirs.iter().min_by_key(|one| one.effective_from))
                .cloned();

            (person, current)
        })
        .collect())
}

/// One person's line of the simulation.
#[derive(Debug)]
pub struct Row {
    pub person: Person,
    pub grade: Option<String>,
    pub pay: Pay,
}

/// What should be settled before the figures are trusted.
#[derive(Debug, Default)]
pub struct Unsettled {
    pub pending_leave: u32,
    pub pending_overtime: u32,
    /// Approved overtime attendance could not confirm, and that not yet worked.
    pub unconfirmed_overtime: u32,
    pub coming_overtime: u32,
    /// Employed in the period with no salary at all, or with days before it.
    pub without_salary: Vec<String>,
    pub partly_without_salary: Vec<String>,
    /// Marked as left with no day to count to.
    pub left_without_date: Vec<String>,
}

#[derive(Debug)]
pub struct Simulation {
    pub from: Date,
    pub to: Date,
    pub rows: Vec<Row>,
    pub unsettled: Unsettled,
}

pub async fn cutoff(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Option<u8>> {
    ports.payroll().cutoff_day(scope).await
}

/// The days of a period; `None` when the month is not one.
pub async fn days_of(ports: &impl Ports, scope: TenantScope, month: &str) -> laravel::Result<Option<(Date, Date)>> {
    let kept = ports.cutoffs().cutoffs(scope).await?;

    Ok(window(month, cutoff(ports, scope).await?, &kept))
}

pub async fn simulate(ports: &impl Ports, scope: TenantScope, month: &str) -> Done<Simulation> {
    let Some((from, to)) = days_of(ports, scope, month).await? else {
        return Ok(Err(PayrollRefusal::BadMonth));
    };
    let held = by_employee(ports.payroll().salaries(scope).await?);
    let worked = ports.records().worked(scope, from, to).await?;
    let mut unsettled = Unsettled {
        pending_leave: worked.pending_leave,
        pending_overtime: worked.pending_overtime,
        ..Unsettled::default()
    };
    for one in &worked.overtime {
        if one.weighted.is_none() {
            unsettled.coming_overtime += 1;
        } else if one.unconfirmed {
            unsettled.unconfirmed_overtime += 1;
        }
    }
    let mut people = ports.organization().people().all(scope).await?;
    people.sort_by(|one, other| one.name.cmp(&other.name));
    let mut rows = Vec::new();
    for person in people {
        if person.joined_on.is_some_and(|joined| joined > to) || person.left_on.is_some_and(|left| left <= from) {
            continue;
        }
        if person.has_left && person.left_on.is_none() {
            unsettled.left_without_date.push(person.name);
            continue;
        }
        let Some(salaries) = held
            .get(&person.id)
            .filter(|salaries| salary_on(salaries, to).is_some())
        else {
            unsettled.without_salary.push(person.name);
            continue;
        };
        let days = ports.records().days(scope, person.id, from, to).await?;
        let unpaid: Vec<Unpaid> = worked
            .unpaid
            .iter()
            .filter(|(employee, _)| *employee == person.id)
            .map(|&(_, one)| one)
            .collect();
        let overtime: Vec<(Date, u32)> = worked
            .overtime
            .iter()
            .filter(|one| one.employee_id == person.id)
            .filter_map(|one| Some((one.day, one.weighted?)))
            .collect();
        let pay = compute(&Inputs {
            days: &days,
            joined_on: person.joined_on,
            left_on: person.left_on,
            salaries,
            unpaid: &unpaid,
            overtime: &overtime,
        });
        if pay.days_without_salary > 0 {
            unsettled.partly_without_salary.push(person.name.clone());
        }
        rows.push(Row {
            grade: salary_on(salaries, to).and_then(|salary| salary.grade.clone()),
            person,
            pay,
        });
    }

    Ok(Ok(Simulation {
        from,
        to,
        rows,
        unsettled,
    }))
}

/// Records that the figures left the application.
pub async fn record_export(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    month: &str,
    rows: usize,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action: AuditAction::Exported,
        subject: format!("payroll:{month}"),
        meta: json!({ "rows": rows }),
    };

    ports.journal().audit(tenant, actor, entry).await
}

fn by_employee(salaries: Vec<Salary>) -> HashMap<u64, Vec<Salary>> {
    let mut held: HashMap<u64, Vec<Salary>> = HashMap::new();
    for salary in salaries {
        held.entry(salary.employee_id).or_default().push(salary);
    }

    held
}
