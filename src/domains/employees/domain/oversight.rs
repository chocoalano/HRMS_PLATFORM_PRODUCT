//! What HR checks after the fact: who took confidential data, how imports went and where the
//! records disagree.

use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{AuditAction, Employee, EmployeeStatus};

/// The audit actions the access log lists: seeing, taking or removing what is confidential.
pub const SENSITIVE_ACTIONS: [AuditAction; 10] = [
    AuditAction::IdentityExportRequested,
    AuditAction::IdentityExportApproved,
    AuditAction::IdentityExportRejected,
    AuditAction::IdentityViewed,
    AuditAction::IdentityUpdated,
    AuditAction::IdentityExported,
    AuditAction::Exported,
    AuditAction::DocumentUploaded,
    AuditAction::DocumentDownloaded,
    AuditAction::DocumentDeleted,
];

/// The same, done in other modules. Their domains record these; only the names are known here.
pub const SENSITIVE_ELSEWHERE: [&str; 10] = [
    "payroll.salary_recorded",
    "payroll.exported",
    "leave.attachment_viewed",
    "attendance.selfie_viewed",
    "attendance.evidence_viewed",
    "ats.candidate_viewed",
    "ats.candidate_cv_downloaded",
    "ats.candidate_consent_evidence_viewed",
    "ats.offer_downloaded",
    "ats.onboarding_evidence_viewed",
];

/// One audit entry as the access log reads it.
#[derive(Clone, Debug)]
pub struct AccessRecord {
    pub id: u64,
    pub action: String,
    pub subject: Option<String>,
    pub actor_sub: Option<String>,
    pub meta: Value,
    pub created_at: Timestamp,
}

/// A problem found in an imported file: the row it is on (`0` for the file as a whole), the column
/// it is in, and what is wrong, in Indonesian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowError {
    pub row: usize,
    pub column: String,
    pub message: String,
}

/// How one import went. `errors` holds the first of them; `error_count` says how many there were.
#[derive(Clone, Debug)]
pub struct ImportRun {
    pub id: u64,
    pub file_name: String,
    pub actor_sub: String,
    pub created: u64,
    pub updated: u64,
    pub errors: Vec<RowError>,
    pub error_count: u64,
    pub created_at: Timestamp,
}

/// Where a list compared with HRMS comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Finance,
    Branch,
}

/// One person as the compared list has them. A value left empty is not compared.
#[derive(Clone, Debug, Default)]
pub struct SourceRow {
    pub employee_number: String,
    pub values: BTreeMap<&'static str, String>,
}

/// The columns, besides the employee number, a compared list may have.
pub const COMPARED: [&str; 5] = ["full_name", "email", "department", "position", "status"];

pub const MISSING_IN_HRMS: &str = "missing_in_hrms";
pub const MISSING_IN_SOURCE: &str = "missing_in_source";

/// One way the list and HRMS differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub employee_number: String,
    /// One of [`COMPARED`], or one of the two ways of being missing.
    pub field: &'static str,
    pub hrms_value: Option<String>,
    pub source_value: Option<String>,
}

/// A difference being followed up.
#[derive(Clone, Debug)]
pub struct Issue {
    pub id: u64,
    pub source: Source,
    pub employee_number: String,
    pub field: String,
    pub hrms_value: Option<String>,
    pub source_value: Option<String>,
    pub owner_sub: Option<String>,
    pub due_on: Date,
    pub resolution: Option<String>,
    pub resolved_at: Option<Timestamp>,
}

/// Where the list and the employees who are still here differ, in the list's order, then those the
/// list leaves out. Letter case and surrounding space are no difference.
pub fn compare(rows: &[SourceRow], employees: &[Employee]) -> Vec<Difference> {
    let by_number: HashMap<String, &Employee> = employees
        .iter()
        .map(|employee| (employee.employee_number.to_lowercase(), employee))
        .collect();
    let mut listed = HashSet::new();
    let mut differences = Vec::new();

    for row in rows {
        let number = row.employee_number.to_lowercase();
        listed.insert(number.clone());
        let Some(employee) = by_number.get(&number) else {
            differences.push(Difference {
                employee_number: row.employee_number.clone(),
                field: MISSING_IN_HRMS,
                hrms_value: None,
                source_value: row.values.get("full_name").cloned(),
            });
            continue;
        };
        for field in COMPARED {
            let Some(theirs) = row.values.get(field) else {
                continue;
            };
            let ours = own_value(employee, field);
            let same = ours
                .as_deref()
                .is_some_and(|ours| ours.trim().to_lowercase() == theirs.trim().to_lowercase());
            if !same {
                differences.push(Difference {
                    employee_number: employee.employee_number.clone(),
                    field,
                    hrms_value: ours,
                    source_value: Some(theirs.clone()),
                });
            }
        }
    }
    differences.extend(
        employees
            .iter()
            .filter(|employee| !employee.status.has_left() && employee.status != EmployeeStatus::Incoming)
            .filter(|employee| !listed.contains(&employee.employee_number.to_lowercase()))
            .map(|employee| Difference {
                employee_number: employee.employee_number.clone(),
                field: MISSING_IN_SOURCE,
                hrms_value: Some(employee.full_name.clone()),
                source_value: None,
            }),
    );

    differences
}

fn own_value(employee: &Employee, field: &str) -> Option<String> {
    match field {
        "full_name" => Some(employee.full_name.clone()),
        "email" => employee.email.clone(),
        "department" => employee.department.clone(),
        "position" => employee.position.clone(),
        "status" => employee
            .snapshot()
            .value()
            .get("status")
            .and_then(Value::as_str)
            .map(str::to_owned),
        _ => None,
    }
}

/// What of a record two people must not share.
type Key = fn(&Employee) -> Option<String>;

/// Records of people still here that share what only one person should have.
pub struct Duplicate<'a> {
    pub field: &'static str,
    pub employees: Vec<&'a Employee>,
}

/// Same email, same phone, or the same name born the same day.
pub fn duplicates(employees: &[Employee]) -> Vec<Duplicate<'_>> {
    let keys: [(&'static str, Key); 3] = [
        ("email", |employee| employee.email.as_deref().map(str::to_lowercase)),
        ("phone", |employee| employee.phone.clone()),
        ("full_name", |employee| {
            let born = employee.birth_date?;

            Some(format!("{}|{born}", employee.full_name.to_lowercase()))
        }),
    ];
    let mut found = Vec::new();
    for (field, key) in keys {
        let mut groups: BTreeMap<String, Vec<&Employee>> = BTreeMap::new();
        for employee in employees.iter().filter(|employee| !employee.status.has_left()) {
            if let Some(value) = key(employee) {
                groups.entry(value).or_default().push(employee);
            }
        }
        found.extend(
            groups
                .into_values()
                .filter(|group| group.len() > 1)
                .map(|employees| Duplicate { field, employees }),
        );
    }

    found
}
