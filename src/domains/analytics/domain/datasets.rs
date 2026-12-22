//! What a report may name, dataset by dataset. The list is written out, not derived: a field a
//! dataset gains later is not offered to reports until someone decides it is. Opaque identifiers are
//! not offered, and nothing the datasets do not publish (identity numbers, bank accounts, base pay) can
//! be named at all. The class of a field is the dataset's own, so there is one place that says it.

use super::dataset::{DatasetSpec, dataset};
use super::fields::Field;

const ALLOWED: [(&str, &[&str]); 14] = [
    (
        "employees.roster",
        &[
            "number",
            "name",
            "department",
            "position",
            "branch_id",
            "branch",
            "status",
            "employment_type",
            "joined_on",
            "left_on",
            "gender",
            "age",
            "tenure_months",
        ],
    ),
    (
        "employees.movements",
        &[
            "number",
            "name",
            "movement",
            "effective_date",
            "employment_type",
            "department",
            "position",
            "branch_id",
            "branch",
        ],
    ),
    (
        "attendance.monthly",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "month",
            "scheduled_days",
            "present_days",
            "late_days",
            "late_minutes",
            "absent_days",
            "exceptions",
        ],
    ),
    (
        "leave.balances",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "leave_type",
            "balance_halves",
            "expired_halves",
        ],
    ),
    (
        "leave.requests",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "leave_type",
            "status",
            "starts_on",
            "ends_on",
            "days_halves",
            "paid",
            "requested_on",
        ],
    ),
    (
        "overtime.monthly",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "month",
            "requests",
            "minutes",
            "weighted_units",
        ],
    ),
    (
        "payroll.period_figures",
        &[
            "period",
            "starts_on",
            "ends_on",
            "state",
            "version",
            "rule_version",
            "employees",
            "gross",
            "net",
            "overtime",
        ],
    ),
    (
        "payroll.person_figures",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "period",
            "ends_on",
            "version",
            "gross",
            "net",
            "overtime",
        ],
    ),
    (
        "ats.requisitions",
        &[
            "number",
            "title",
            "department",
            "status",
            "headcount",
            "hired",
            "opened_on",
            "closed_on",
            "target_on",
        ],
    ),
    (
        "ats.pipeline",
        &[
            "requisition_number",
            "department",
            "status",
            "applied_on",
            "hired_on",
            "opened_on",
            "stage",
            "stage_position",
            "ended_here",
            "offer_status",
            "offer_sent_on",
        ],
    ),
    (
        "performance.goal_progress",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "cycle",
            "starts_on",
            "ends_on",
            "plan_status",
            "goals",
            "achieved",
        ],
    ),
    (
        "performance.review_progress",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "cycle",
            "starts_on",
            "ends_on",
            "assigned",
            "sent",
        ],
    ),
    (
        "performance.results",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "cycle",
            "starts_on",
            "ends_on",
            "score_hundredths",
            "box_number",
            "version",
        ],
    ),
    (
        "lms.enrollments",
        &[
            "number",
            "name",
            "department",
            "branch_id",
            "branch",
            "course",
            "assigned_on",
            "due_on",
            "completed_on",
            "status",
            "left",
            "seconds",
            "score",
            "attempts",
        ],
    ),
];

/// The fields of one dataset that a report may name.
#[derive(Clone, Copy, Debug)]
pub struct Allowlist {
    pub spec: &'static DatasetSpec,
    names: &'static [&'static str],
}

impl Allowlist {
    pub const fn key(&self) -> &'static str {
        self.spec.key
    }

    /// The field, with its kind and class, if the report may name it.
    pub fn field(&self, name: &str) -> Option<Field> {
        let name = self.names.iter().find(|allowed| **allowed == name)?;
        let spec = self.spec.field(name)?;

        Some(Field {
            name: spec.name,
            kind: spec.kind,
            class: spec.class,
        })
    }

    pub fn names(&self) -> &'static [&'static str] {
        self.names
    }

    pub fn fields(&self) -> impl Iterator<Item = Field> + '_ {
        self.names.iter().filter_map(|name| self.field(name))
    }
}

/// The list of a dataset, if the code publishes one.
pub fn allowlist(key: &str) -> Option<Allowlist> {
    let (key, names) = ALLOWED.iter().find(|(allowed, _)| *allowed == key)?;

    Some(Allowlist {
        spec: dataset(key)?,
        names,
    })
}

pub fn allowlists() -> Vec<Allowlist> {
    ALLOWED.iter().filter_map(|(key, _)| allowlist(key)).collect()
}
