//! Where the records disagree: among themselves, and with the lists Finance and the branches keep.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{
    AccountDirectory, DocumentRepository, EmployeeRepository, OversightRepository, PermissionRepository,
    SignatureRepository,
};
use crate::domains::employees::domain::{
    Account, AuditAction, AuditEntry, COMPARED, Document, Employee, EmployeeCriteria, EmployeeStatus, Issue,
    SignatureRequest, SignatureState, Source, SourceRow, compare, duplicates,
};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::files::spreadsheet::SheetRow;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The column every compared list has.
const NUMBER: &str = "employee_number";
/// How long a difference has before it is late.
const DAYS_TO_SETTLE: i64 = 7;
const GONE: &str = "Tidak ditemukan lagi pada unggahan berikutnya.";

/// The people an uploaded list names, or what is wrong with it, in Indonesian. The first row names
/// the columns, in any order or case; columns not in [`COMPARED`] are not read.
pub fn source_rows(rows: Vec<SheetRow>) -> Result<Vec<SourceRow>, String> {
    let mut rows = rows.into_iter();
    let names: Vec<String> = match rows.next() {
        Some(header) => header.cells.iter().map(|name| name.trim().to_lowercase()).collect(),
        None => return Err("Berkas kosong.".to_owned()),
    };
    let at = |column: &str| names.iter().position(|name| name == column);
    let Some(number) = at(NUMBER) else {
        return Err(format!("Kolom {NUMBER} tidak ada di baris judul."));
    };

    let mut listed = HashSet::new();
    let mut found = Vec::new();
    for row in rows {
        let cell = |position: usize| row.cells.get(position).filter(|cell| !cell.is_empty()).cloned();
        let Some(employee_number) = cell(number) else {
            return Err(format!("Baris {}: {NUMBER} kosong.", row.number));
        };
        if !listed.insert(employee_number.to_lowercase()) {
            return Err(format!(
                "Baris {}: nomor {employee_number} tertulis dua kali.",
                row.number
            ));
        }
        let values = COMPARED
            .iter()
            .filter_map(|column| Some((*column, at(column).and_then(cell)?)))
            .collect();
        found.push(SourceRow {
            employee_number,
            values,
        });
    }
    if found.is_empty() {
        return Err("Berkas tidak berisi data.".to_owned());
    }

    Ok(found)
}

pub struct Checks {
    pub duplicates: Vec<(&'static str, Vec<Employee>)>,
    /// Still here, and nobody signs in as them.
    pub unlinked: Vec<Employee>,
    /// Papers past their last day, with whose they are.
    pub stale_documents: Vec<(Employee, Document)>,
    /// Letters refused, or waiting longer than a difference has to be settled.
    pub unsigned: Vec<(Employee, SignatureRequest)>,
}

pub async fn checks(ports: &impl Ports, scope: TenantScope, today: Date) -> laravel::Result<Checks> {
    let employees = ports.employees().matching(scope, &EmployeeCriteria::default()).await?;
    let found = duplicates(&employees)
        .into_iter()
        .map(|duplicate| (duplicate.field, duplicate.employees.into_iter().cloned().collect()))
        .collect();
    let unlinked = employees
        .iter()
        // Someone not yet started is linked when they are invited, a week before.
        .filter(|employee| {
            !employee.status.has_left() && employee.status != EmployeeStatus::Incoming && employee.user_id.is_none()
        })
        .cloned()
        .collect();
    let here: HashMap<u64, &Employee> = employees
        .iter()
        .filter(|employee| !employee.status.has_left())
        .map(|employee| (employee.id, employee))
        .collect();
    let stale_documents = ports
        .documents()
        .expiring(scope)
        .await?
        .into_iter()
        .filter(|document| document.details.expires_on.is_some_and(|ends| ends < today))
        .filter_map(|document| Some(((*here.get(&document.employee_id)?).clone(), document)))
        .collect();

    let unsigned = unsigned(ports, scope, &employees).await?;

    Ok(Checks {
        unsigned,
        duplicates: found,
        unlinked,
        stale_documents,
    })
}

/// The letters someone has to follow up: refused and not made again, or sent and left waiting.
async fn unsigned(
    ports: &impl Ports,
    scope: TenantScope,
    employees: &[Employee],
) -> laravel::Result<Vec<(Employee, SignatureRequest)>> {
    let overdue = laravel::now().timestamp() - (24 * DAYS_TO_SETTLE).hours();
    let by_id: HashMap<u64, &Employee> = employees.iter().map(|employee| (employee.id, employee)).collect();
    let mut newest = HashSet::new();
    let mut found = Vec::new();
    // Newest first, so only the last letter of one name for one person speaks.
    for request in ports.signatures().unsettled(scope).await? {
        if !newest.insert((request.employee_id, request.title.clone())) {
            continue;
        }
        let waiting = request.hr_signed_at.is_some_and(|sent| sent < overdue);
        if request.state != SignatureState::Declined && !waiting {
            continue;
        }
        if let Some(employee) = by_id.get(&request.employee_id) {
            found.push(((*employee).clone(), request));
        }
    }

    Ok(found)
}

/// The items still open, with the name of whoever each is with.
pub async fn issues(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<(Issue, Option<String>)>> {
    let mut names: HashMap<String, Option<String>> = HashMap::new();
    let mut named = Vec::new();
    for issue in ports.oversight().open_issues(scope).await? {
        let owner = match &issue.owner_sub {
            None => None,
            Some(sub) => {
                if !names.contains_key(sub) {
                    let name = ports.accounts().by_sub(sub).await?.map(|account| account.name);
                    names.insert(sub.clone(), name);
                }
                names[sub].clone()
            }
        };
        named.push((issue, owner));
    }

    Ok(named)
}

/// Who an item can be given to: those who may change employees.
pub async fn owners(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Vec<Account>> {
    ports.permissions().holding(tenant, permission::EMPLOYEES_UPDATE).await
}

/// Opens an item for each new difference, refreshes those still there and settles those that are
/// gone. Says how many differences the list has.
pub async fn upload(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    source: Source,
    rows: Vec<SourceRow>,
) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let employees = ports.employees().matching(scope, &EmployeeCriteria::default()).await?;
    let differences = compare(&rows, &employees);
    let today: Date = tenancy::today();
    let due = today
        .checked_add(DAYS_TO_SETTLE.days())
        .expect("a week from today is a date");

    db::transaction(async |_| {
        ports.oversight().take_source(scope, source).await?;
        let mut open: HashMap<(String, String), u64> = ports
            .oversight()
            .open_issues(scope)
            .await?
            .into_iter()
            .filter(|issue| issue.source == source)
            .map(|issue| ((issue.employee_number, issue.field), issue.id))
            .collect();
        for difference in &differences {
            let key = (difference.employee_number.clone(), difference.field.to_owned());
            match open.remove(&key) {
                Some(id) => ports.oversight().update_values(scope, id, difference).await?,
                None => ports.oversight().open_issue(scope, source, difference, due).await?,
            }
        }
        for id in open.into_values() {
            ports.oversight().settle(scope, id, GONE, None).await?;
        }
        let entry = AuditEntry {
            action: AuditAction::ReconciliationCompared,
            subject: "employees".to_owned(),
            meta: json!({ "source": source, "rows": rows.len(), "differences": differences.len() }),
            before: None,
            after: None,
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(differences.len())
    })
    .await
}

/// What came of giving an item to someone.
#[derive(Debug, PartialEq, Eq)]
pub enum Assignment {
    Done,
    NotOpen,
    NotEligible,
}

pub async fn assign(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    owner: Option<&str>,
) -> laravel::Result<Assignment> {
    let scope = TenantScope::of(tenant);
    if let Some(owner) = owner
        && !owners(ports, tenant).await?.iter().any(|account| account.sub == owner)
    {
        return Ok(Assignment::NotEligible);
    }

    db::transaction(async |_| {
        if !ports.oversight().assign(scope, id, owner).await? {
            return Ok(Assignment::NotOpen);
        }
        record(ports, tenant, actor, AuditAction::ReconciliationAssigned, id).await?;

        Ok(Assignment::Done)
    })
    .await
}

/// `false` when there is no such open item.
pub async fn resolve(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    resolution: &str,
) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !ports
            .oversight()
            .settle(scope, id, resolution, Some(&actor.sub))
            .await?
        {
            return Ok(false);
        }
        record(ports, tenant, actor, AuditAction::ReconciliationResolved, id).await?;

        Ok(true)
    })
    .await
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    action: AuditAction,
    issue: u64,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: format!("reconciliation:{issue}"),
        meta: json!({ "issue": issue }),
        before: None,
        after: None,
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}
