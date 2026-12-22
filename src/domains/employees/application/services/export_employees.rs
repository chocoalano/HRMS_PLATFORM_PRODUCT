use std::collections::HashMap;

use laravel::time::civil::Date;
use serde_json::{Map, Value, json};

use crate::domains::employees::application::commands::{COLUMNS, EmployeeFilters};
use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{EmployeeRepository, EmploymentRepository};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Employee, EmployeeStatus, EmploymentChange, EmploymentType,
};
use crate::shared::auth::User;
use crate::shared::files::pdf::{self, Paper};
use crate::shared::files::spreadsheet::{self, safe_cell};
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

#[derive(Clone, Copy)]
pub enum Format {
    Xlsx,
    Csv,
    Pdf,
}

impl Format {
    /// `None` for a format that is not offered; nothing asked for is a spreadsheet.
    pub fn parse(requested: Option<&str>) -> Option<Self> {
        match requested {
            None => Some(Self::Xlsx),
            Some("xlsx") => Some(Self::Xlsx),
            Some("csv") => Some(Self::Csv),
            Some("pdf") => Some(Self::Pdf),
            Some(_) => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Csv => "csv",
            Self::Pdf => "pdf",
        }
    }
}

/// The columns asked for, in the order of the file; nothing asked is all of them. `None` when what
/// is asked names no column, or one that may not be exported.
pub fn columns(requested: Option<&str>) -> Option<Vec<&'static str>> {
    let Some(requested) = requested else {
        return Some(COLUMNS.to_vec());
    };
    let wanted: Vec<&str> = requested.split(',').map(str::trim).collect();
    if wanted.iter().any(|name| !COLUMNS.contains(name)) {
        return None;
    }

    Some(COLUMNS.into_iter().filter(|column| wanted.contains(column)).collect())
}

/// What an export is asked for.
pub struct Request<'a> {
    pub filters: &'a EmployeeFilters,
    pub format: Format,
    pub columns: &'a [&'static str],
    pub purpose: &'a str,
}

/// The tenant's employees that the list filters match, as the bytes of a file, with its audit event.
/// A file nobody can account for is not handed out: if the event cannot be kept, there is no file.
pub async fn run(ports: &impl Ports, tenant: &Tenant, actor: &User, request: Request<'_>) -> laravel::Result<Vec<u8>> {
    let Request {
        filters,
        format,
        columns,
        purpose,
    } = request;
    let scope = TenantScope::of(tenant);
    let employees = ports.employees().matching(scope, &filters.criteria()).await?;
    let employed = employed(ports.employments().applied(scope).await?);
    let rows = only(rows(&employees, &employed), columns);
    let bytes = match format {
        Format::Xlsx => spreadsheet::xlsx_bytes(&rows)?,
        Format::Csv => spreadsheet::csv_bytes(&rows)?,
        Format::Pdf => printed(&rows, actor, purpose),
    };

    let entry = AuditEntry {
        action: AuditAction::Exported,
        subject: "employees".to_owned(),
        meta: json!({
            "format": format.extension(),
            "count": employees.len(),
            "filters": applied(filters),
            "purpose": purpose,
            "columns": columns,
        }),
        before: None,
        after: None,
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(bytes)
}

/// The rows with just these columns.
fn only(rows: Vec<Vec<String>>, columns: &[&str]) -> Vec<Vec<String>> {
    let kept: Vec<usize> = COLUMNS
        .iter()
        .enumerate()
        .filter(|(_, column)| columns.contains(column))
        .map(|(at, _)| at)
        .collect();

    rows.into_iter()
        .map(|row| kept.iter().map(|at| row[*at].clone()).collect())
        .collect()
}

/// A PDF whose every page says it is secret, who took it, when and what for.
fn printed(rows: &[Vec<String>], actor: &User, purpose: &str) -> Vec<u8> {
    let paper = Paper::Landscape;
    let (head, body) = pdf::table(rows, paper.width());
    let notice = format!(
        "RAHASIA. Diekspor oleh {} ({}) pada {}. Keperluan: {purpose}",
        actor.name,
        actor.email,
        tenancy::stamp(laravel::now().timestamp()),
    );
    let heading: Vec<String> = [notice, String::new()].into_iter().chain(head).collect();

    pdf::document(paper, &heading, &body)
}

/// The filters that narrowed the export. The page number is not one of them.
pub(super) fn applied(filters: &EmployeeFilters) -> Value {
    let mut applied = Map::new();
    if let Some(term) = filters.q.as_deref().filter(|term| !term.trim().is_empty()) {
        applied.insert("q".to_owned(), json!(term));
    }
    if let Some(status) = filters.status {
        applied.insert("status".to_owned(), json!(status));
    }
    if let Some(department) = filters.department.as_deref() {
        applied.insert("department".to_owned(), json!(department));
    }

    Value::Object(applied)
}

/// How someone is employed: the kind of agreement and, when it has one, its last day.
pub type Employed = (EmploymentType, Option<Date>);

/// Each employee's agreement as it stands, from their applied changes.
pub fn employed(changes: Vec<EmploymentChange>) -> HashMap<u64, Employed> {
    let mut by_employee: HashMap<u64, Vec<EmploymentChange>> = HashMap::new();
    for change in changes {
        by_employee.entry(change.employee_id).or_default().push(change);
    }

    by_employee
        .into_iter()
        .filter_map(|(employee, changes)| {
            let newest = EmploymentChange::in_force(&changes)?;

            Some((employee, (newest.terms.employment_type, newest.terms.contract_end)))
        })
        .collect()
}

/// The header and one row per employee, as text in the order of `COLUMNS`. Dates are `YYYY-MM-DD`,
/// the status and gender are what is stored, and what is missing is empty. Every value is made safe
/// for a spreadsheet, so the CSV and the xlsx hold the same text.
pub fn rows(employees: &[Employee], employed: &HashMap<u64, Employed>) -> Vec<Vec<String>> {
    let header = COLUMNS.iter().map(|name| (*name).to_owned()).collect();
    let body = employees.iter().map(|employee| {
        let (kind, ends) = match employed.get(&employee.id) {
            Some((kind, ends)) => (kind.as_str(), *ends),
            None => ("", None),
        };

        [
            employee.employee_number.as_str(),
            employee.full_name.as_str(),
            text(employee.email.as_deref()),
            text(employee.phone.as_deref()),
            &employee.birth_date.map(|date| date.to_string()).unwrap_or_default(),
            text(employee.gender.as_deref()),
            text(employee.department.as_deref()),
            text(employee.position.as_deref()),
            &employee.hire_date.map(|date| date.to_string()).unwrap_or_default(),
            status(employee.status),
            text(employee.address.as_deref()),
            kind,
            &ends.map(|date| date.to_string()).unwrap_or_default(),
        ]
        .into_iter()
        .map(safe_cell)
        .collect()
    });

    std::iter::once(header).chain(body).collect()
}

fn text(value: Option<&str>) -> &str {
    value.unwrap_or_default()
}

fn status(status: EmployeeStatus) -> &'static str {
    match status {
        EmployeeStatus::Active => "active",
        EmployeeStatus::Inactive => "inactive",
        EmployeeStatus::Terminated => "terminated",
        EmployeeStatus::Resigned => "resigned",
        EmployeeStatus::Incoming => "incoming",
    }
}
