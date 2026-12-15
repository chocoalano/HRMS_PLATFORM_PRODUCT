//! The access log and the imports, with the names of who did each.

use std::collections::HashMap;

use laravel::pagination::Paginator;

use crate::domains::employees::application::ports::Ports;
use crate::domains::employees::domain::repositories::{AccountDirectory, EmployeeRepository, OversightRepository};
use crate::domains::employees::domain::{AccessRecord, ImportRun, RowError, SENSITIVE_ACTIONS, SENSITIVE_ELSEWHERE};
use crate::shared::tenancy::{Tenant, TenantScope};

/// How many imports the page shows.
const RUNS: u64 = 20;

/// Who saw, took or removed confidential data, the latest first, and the names behind the ids.
pub async fn access_log(
    ports: &impl Ports,
    scope: TenantScope,
    per_page: u64,
    page: Option<u64>,
) -> laravel::Result<(Paginator<AccessRecord>, HashMap<String, String>)> {
    let actions = SENSITIVE_ACTIONS
        .iter()
        .map(|action| action.as_str())
        .chain(SENSITIVE_ELSEWHERE)
        .map(str::to_owned)
        .collect();
    let entries = ports.oversight().access_log(scope, actions, per_page, page).await?;
    let subs = entries.items().iter().filter_map(|entry| entry.actor_sub.clone());
    let names = names(ports, subs.collect()).await?;
    let ids = entries.items().iter().filter_map(employee_id).collect();
    let numbers: HashMap<u64, String> = ports
        .employees()
        .by_ids(scope, ids)
        .await?
        .into_iter()
        .map(|employee| (employee.id, employee.employee_number))
        .collect();
    let entries = entries.map(|mut entry| {
        if let Some(number) = employee_id(&entry).and_then(|id| numbers.get(&id)) {
            entry.subject = Some(number.clone());
        }
        entry
    });

    Ok((entries, names))
}

/// Other modules name a person by id; the log shows the employee number.
fn employee_id(entry: &AccessRecord) -> Option<u64> {
    entry.subject.as_deref()?.strip_prefix("employee:")?.parse().ok()
}

pub async fn keep_import(
    ports: &impl Ports,
    tenant: &Tenant,
    actor_sub: &str,
    file_name: &str,
    written: (u64, u64),
    errors: &[RowError],
) -> laravel::Result<()> {
    ports
        .oversight()
        .add_import_run(TenantScope::of(tenant), file_name, actor_sub, written, errors)
        .await
}

pub async fn imports(
    ports: &impl Ports,
    scope: TenantScope,
) -> laravel::Result<(Vec<ImportRun>, HashMap<String, String>)> {
    let runs = ports.oversight().import_runs(scope, RUNS).await?;
    let subs = runs.iter().map(|run| run.actor_sub.clone()).collect();
    let names = names(ports, subs).await?;

    Ok((runs, names))
}

async fn names(ports: &impl Ports, mut subs: Vec<String>) -> laravel::Result<HashMap<String, String>> {
    subs.sort();
    subs.dedup();
    let mut names = HashMap::new();
    for sub in subs {
        if let Some(account) = ports.accounts().by_sub(&sub).await? {
            names.insert(sub, account.name);
        }
    }

    Ok(names)
}
