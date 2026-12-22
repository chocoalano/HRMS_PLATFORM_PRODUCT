//! Reading employees, with what a list or a record page shows beside them.

use std::collections::HashMap;

use laravel::pagination::Paginator;
use laravel::prelude::OrAbort;

use super::manage_access;
use crate::domains::employees::application::commands::EmployeeFilters;
use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::application::services::export_employees::{self, Employed};
use crate::domains::employees::domain::repositories::{
    AccountDirectory, EmployeeRepository, EmploymentRepository, HistoryRepository,
};
use crate::domains::employees::domain::{Employee, HistoryEntry, LoginAccess, StatusCounts};
use crate::shared::tenancy::TenantScope;

/// Where the login of each of some employees stands.
pub struct Logins {
    pub rows: HashMap<u64, LoginAccess>,
    pub problems: HashMap<u64, &'static str>,
}

/// The employee of the tenant, or `404`. One of another tenant, or one that was deleted, is
/// answered exactly like one that never existed.
pub async fn find(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Employee> {
    ports.employees().find(scope, id).await?.or_abort(404)
}

pub async fn page(
    ports: &impl Ports,
    scope: TenantScope,
    filters: &EmployeeFilters,
    per_page: u64,
) -> laravel::Result<Paginator<Employee>> {
    ports
        .employees()
        .list_page(scope, &filters.criteria(), per_page, filters.page.map(u64::from))
        .await
}

pub async fn logins(ports: &impl Ports, scope: TenantScope, employees: &[Employee]) -> laravel::Result<Logins> {
    let ids = employees.iter().map(|employee| employee.id).collect();

    Ok(Logins {
        rows: manage_access::rows(ports, scope, ids).await?,
        problems: manage_access::email_problems(ports, scope, employees).await?,
    })
}

/// Counts the whole tenant, whatever a list is filtered by.
pub async fn status_counts(ports: &impl Ports, scope: TenantScope) -> laravel::Result<StatusCounts> {
    ports.employees().status_counts(scope).await
}

/// Everyone on record, those who left included. It ignores branch limits, so it answers "is this
/// person already here" and nothing that is shown to someone limited.
pub async fn everyone(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Employee>> {
    ports.employees().everyone(scope).await
}

/// The record linked to the account, if any.
pub async fn of_account(ports: &impl Ports, scope: TenantScope, user_id: u64) -> laravel::Result<Option<Employee>> {
    Ok(of_accounts(ports, scope, vec![user_id]).await?.remove(&user_id))
}

/// The records linked to these accounts, by account.
pub async fn of_accounts(
    ports: &impl Ports,
    scope: TenantScope,
    user_ids: Vec<u64>,
) -> laravel::Result<HashMap<u64, Employee>> {
    Ok(ports
        .employees()
        .by_accounts(scope, user_ids)
        .await?
        .into_iter()
        .filter_map(|employee| Some((employee.user_id?, employee)))
        .collect())
}

/// The ticked employees of the tenant, ordered by number.
pub async fn selected(ports: &impl Ports, scope: TenantScope, ids: Vec<u64>) -> laravel::Result<Vec<Employee>> {
    ports.employees().by_ids(scope, ids).await
}

/// What the employee's record was and became, the latest first, with the name of whoever changed it.
pub async fn history(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
) -> laravel::Result<Vec<(HistoryEntry, Option<String>)>> {
    let entries = ports.history().of_employee(scope, employee.id).await?;
    let mut names: HashMap<String, Option<String>> = HashMap::new();
    let mut named = Vec::with_capacity(entries.len());
    for entry in entries {
        let actor = match &entry.actor_sub {
            None => None,
            Some(sub) => {
                if !names.contains_key(sub) {
                    let name = ports.accounts().by_sub(sub).await?.map(|account| account.name);
                    names.insert(sub.clone(), name);
                }
                names[sub].clone()
            }
        };
        named.push((entry, actor));
    }

    Ok(named)
}

/// How each employee of the tenant is employed now, by employee.
pub async fn employed(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Employed>> {
    Ok(export_employees::employed(ports.employments().applied(scope).await?))
}
