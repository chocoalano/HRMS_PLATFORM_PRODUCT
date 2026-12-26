//! What a domain publishes for counting: the dataset's grain and fields, the rows, and the filters a
//! reader may narrow them with. A filter only narrows: there is no field for a tenant or a branch to
//! be named in, and the rows a reader gets are those of their audience.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::audience::Audience;
use super::errors::AnalyticsRefusal;
use super::metrics::Sensitivity;

/// A cell of a row. Narrow on purpose.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    /// Whole rupiah.
    Money(i64),
    Text(String),
    Date(Date),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Bool,
    Int,
    Money,
    Text,
    Date,
}

impl Value {
    fn fits(&self, kind: FieldKind) -> bool {
        matches!(
            (self, kind),
            (Self::Bool(_), FieldKind::Bool)
                | (Self::Int(_), FieldKind::Int)
                | (Self::Money(_), FieldKind::Money)
                | (Self::Text(_), FieldKind::Text)
                | (Self::Date(_), FieldKind::Date)
        )
    }
}

/// One field a dataset offers. What is `restricted` (identity numbers, bank accounts, base pay) has no
/// class here: it is not offered at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSpec {
    pub name: &'static str,
    pub kind: FieldKind,
    pub class: Sensitivity,
    pub nullable: bool,
}

const fn field(name: &'static str, kind: FieldKind, class: Sensitivity, nullable: bool) -> FieldSpec {
    FieldSpec {
        name,
        kind,
        class,
        nullable,
    }
}

/// The most rows one reading of a dataset, one run of a report and one export may hold. More is refused,
/// never cut short: a report that drops rows without saying so is not what it says it is. This is the
/// only place the number is written; `TOO_MANY_ROWS` says it in words and a test keeps them together.
pub const ROW_LIMIT: usize = 100_000;

/// What a person is told when a result is over `ROW_LIMIT`. It names no dataset, no field and no row.
pub const TOO_MANY_ROWS: &str = "Hasilnya lebih dari 100.000 baris: persempit filter atau periode.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatasetSpec {
    /// `domain.name`.
    pub key: &'static str,
    /// What one row is.
    pub grain: &'static str,
    pub fields: &'static [FieldSpec],
    /// The narrowest view that may read it at all. A dataset with no employee as its grain is the
    /// company's alone.
    pub floor: Audience,
    pub max_rows: usize,
}

impl DatasetSpec {
    pub fn field(&self, name: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// The most sensitive of the fields, which is what an export of all of them is classed as.
    pub fn class(&self) -> Sensitivity {
        self.fields
            .iter()
            .map(|field| field.class)
            .max()
            .unwrap_or(Sensitivity::Internal)
    }

    /// What is wrong with a row an adapter made, if anything: a missing or extra field, or a value of
    /// another kind.
    pub fn mismatch(&self, row: &Row) -> Option<String> {
        if let Some(name) = row.names().find(|name| self.field(name).is_none()) {
            return Some(format!("`{name}` is not a field of {}", self.key));
        }
        for spec in self.fields {
            match row.get(spec.name) {
                None => return Some(format!("`{}` is missing from a row of {}", spec.name, self.key)),
                Some(Value::Null) if spec.nullable => {}
                Some(value) if value.fits(spec.kind) => {}
                Some(value) => return Some(format!("`{}` of {} holds {value:?}", spec.name, self.key)),
            }
        }

        None
    }

    /// Refuses a reader whose view is narrower than the dataset's floor.
    pub fn open_to(&self, audience: Audience) -> Result<(), AnalyticsRefusal> {
        if audience.reaches(self.floor) {
            Ok(())
        } else {
            Err(AnalyticsRefusal::BeyondScope)
        }
    }
}

const ROSTER_FIELDS: [FieldSpec; 14] = [
    field("employee_id", FieldKind::Int, Sensitivity::Internal, false),
    field("number", FieldKind::Text, Sensitivity::Confidential, false),
    field("name", FieldKind::Text, Sensitivity::Confidential, false),
    field("department", FieldKind::Text, Sensitivity::Internal, true),
    field("position", FieldKind::Text, Sensitivity::Internal, true),
    field("branch_id", FieldKind::Int, Sensitivity::Internal, true),
    field("branch", FieldKind::Text, Sensitivity::Internal, true),
    field("status", FieldKind::Text, Sensitivity::Confidential, false),
    field("employment_type", FieldKind::Text, Sensitivity::Internal, true),
    field("joined_on", FieldKind::Date, Sensitivity::Confidential, true),
    field("left_on", FieldKind::Date, Sensitivity::Confidential, true),
    field("gender", FieldKind::Text, Sensitivity::Confidential, true),
    field("age", FieldKind::Int, Sensitivity::Confidential, true),
    field("tenure_months", FieldKind::Int, Sensitivity::Confidential, true),
];

const MOVEMENT_FIELDS: [FieldSpec; 10] = [
    field("employee_id", FieldKind::Int, Sensitivity::Internal, false),
    field("number", FieldKind::Text, Sensitivity::Confidential, false),
    field("name", FieldKind::Text, Sensitivity::Confidential, false),
    field("movement", FieldKind::Text, Sensitivity::Confidential, false),
    field("effective_date", FieldKind::Date, Sensitivity::Confidential, false),
    field("employment_type", FieldKind::Text, Sensitivity::Internal, false),
    field("department", FieldKind::Text, Sensitivity::Internal, true),
    field("position", FieldKind::Text, Sensitivity::Internal, true),
    field("branch_id", FieldKind::Int, Sensitivity::Internal, true),
    field("branch", FieldKind::Text, Sensitivity::Internal, true),
];

/// Everyone in the workforce, those who left included, as of the last day of the period.
pub const EMPLOYEES_ROSTER: DatasetSpec = DatasetSpec {
    key: "employees.roster",
    grain: "satu baris per karyawan",
    fields: &ROSTER_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// The changes of employment that took effect in the period.
pub const EMPLOYEES_MOVEMENTS: DatasetSpec = DatasetSpec {
    key: "employees.movements",
    grain: "satu baris per perubahan kepegawaian yang berlaku",
    fields: &MOVEMENT_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// Who a row is of, and where they work: the start of every dataset that has a person as its grain.
macro_rules! person_fields {
    ($($more:expr),* $(,)?) => {
        [
            field("employee_id", FieldKind::Int, Sensitivity::Internal, false),
            field("number", FieldKind::Text, Sensitivity::Confidential, false),
            field("name", FieldKind::Text, Sensitivity::Confidential, false),
            field("department", FieldKind::Text, Sensitivity::Internal, true),
            field("branch_id", FieldKind::Int, Sensitivity::Internal, true),
            field("branch", FieldKind::Text, Sensitivity::Internal, true),
            $($more),*
        ]
    };
}

const ATTENDANCE_FIELDS: [FieldSpec; 13] = person_fields![
    field("month", FieldKind::Date, Sensitivity::Internal, false),
    field("scheduled_days", FieldKind::Int, Sensitivity::Confidential, false),
    field("present_days", FieldKind::Int, Sensitivity::Confidential, false),
    field("late_days", FieldKind::Int, Sensitivity::Confidential, false),
    field("late_minutes", FieldKind::Int, Sensitivity::Confidential, false),
    field("absent_days", FieldKind::Int, Sensitivity::Confidential, false),
    field("exceptions", FieldKind::Int, Sensitivity::Confidential, false),
];

const LEAVE_BALANCE_FIELDS: [FieldSpec; 9] = person_fields![
    field("leave_type", FieldKind::Text, Sensitivity::Confidential, false),
    field("balance_halves", FieldKind::Int, Sensitivity::Confidential, false),
    field("expired_halves", FieldKind::Int, Sensitivity::Confidential, false),
];

const LEAVE_REQUEST_FIELDS: [FieldSpec; 13] = person_fields![
    field("leave_type", FieldKind::Text, Sensitivity::Confidential, false),
    field("status", FieldKind::Text, Sensitivity::Internal, false),
    field("starts_on", FieldKind::Date, Sensitivity::Internal, false),
    field("ends_on", FieldKind::Date, Sensitivity::Internal, false),
    field("days_halves", FieldKind::Int, Sensitivity::Internal, false),
    field("paid", FieldKind::Bool, Sensitivity::Internal, false),
    field("requested_on", FieldKind::Date, Sensitivity::Internal, false),
];

const OVERTIME_FIELDS: [FieldSpec; 10] = person_fields![
    field("month", FieldKind::Date, Sensitivity::Internal, false),
    field("requests", FieldKind::Int, Sensitivity::Internal, false),
    field("minutes", FieldKind::Int, Sensitivity::Internal, false),
    field("weighted_units", FieldKind::Int, Sensitivity::Internal, false),
];

/// What each person's attendance came to in each month they had shifts, by the clock of their site.
pub const ATTENDANCE_MONTHLY: DatasetSpec = DatasetSpec {
    key: "attendance.monthly",
    grain: "satu baris per karyawan per bulan",
    fields: &ATTENDANCE_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// What is left of each kind of leave, of those who work here on the last day of the period.
pub const LEAVE_BALANCES: DatasetSpec = DatasetSpec {
    key: "leave.balances",
    grain: "satu baris per karyawan per jenis cuti",
    fields: &LEAVE_BALANCE_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// The requests that touch the period, without what was said in them and without their attachment.
pub const LEAVE_REQUESTS: DatasetSpec = DatasetSpec {
    key: "leave.requests",
    grain: "satu baris per pengajuan cuti",
    fields: &LEAVE_REQUEST_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// The overtime that was approved and worked, in minutes. What it is paid is payroll's to say.
pub const OVERTIME_MONTHLY: DatasetSpec = DatasetSpec {
    key: "overtime.monthly",
    grain: "satu baris per karyawan per bulan",
    fields: &OVERTIME_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

const PAYROLL_PERIOD_FIELDS: [FieldSpec; 11] = [
    field("period", FieldKind::Text, Sensitivity::Internal, false),
    field("starts_on", FieldKind::Date, Sensitivity::Internal, false),
    field("ends_on", FieldKind::Date, Sensitivity::Internal, false),
    field("state", FieldKind::Text, Sensitivity::Internal, false),
    field("version", FieldKind::Int, Sensitivity::Internal, false),
    field("snapshot_id", FieldKind::Int, Sensitivity::Internal, false),
    field("rule_version", FieldKind::Text, Sensitivity::Internal, false),
    field("employees", FieldKind::Int, Sensitivity::Confidential, false),
    field("gross", FieldKind::Money, Sensitivity::Sensitive, false),
    field("net", FieldKind::Money, Sensitivity::Sensitive, false),
    field("overtime", FieldKind::Money, Sensitivity::Sensitive, false),
];

const PAYROLL_PERSON_FIELDS: [FieldSpec; 13] = person_fields![
    field("period", FieldKind::Text, Sensitivity::Internal, false),
    field("ends_on", FieldKind::Date, Sensitivity::Internal, false),
    field("version", FieldKind::Int, Sensitivity::Internal, false),
    field("snapshot_id", FieldKind::Int, Sensitivity::Internal, false),
    field("gross", FieldKind::Money, Sensitivity::Sensitive, false),
    field("net", FieldKind::Money, Sensitivity::Sensitive, false),
    field("overtime", FieldKind::Money, Sensitivity::Sensitive, false),
];

const ATS_REQUISITION_FIELDS: [FieldSpec; 10] = [
    field("requisition_id", FieldKind::Int, Sensitivity::Internal, false),
    field("number", FieldKind::Text, Sensitivity::Internal, false),
    field("title", FieldKind::Text, Sensitivity::Internal, false),
    field("department", FieldKind::Text, Sensitivity::Internal, true),
    field("status", FieldKind::Text, Sensitivity::Internal, false),
    field("headcount", FieldKind::Int, Sensitivity::Internal, false),
    field("hired", FieldKind::Int, Sensitivity::Internal, false),
    field("opened_on", FieldKind::Date, Sensitivity::Internal, false),
    field("closed_on", FieldKind::Date, Sensitivity::Internal, true),
    field("target_on", FieldKind::Date, Sensitivity::Internal, false),
];

const ATS_PIPELINE_FIELDS: [FieldSpec; 13] = [
    field("application_id", FieldKind::Int, Sensitivity::Internal, false),
    field("requisition_id", FieldKind::Int, Sensitivity::Internal, false),
    field("requisition_number", FieldKind::Text, Sensitivity::Internal, false),
    field("department", FieldKind::Text, Sensitivity::Internal, true),
    field("status", FieldKind::Text, Sensitivity::Internal, false),
    field("applied_on", FieldKind::Date, Sensitivity::Internal, false),
    field("hired_on", FieldKind::Date, Sensitivity::Internal, true),
    field("opened_on", FieldKind::Date, Sensitivity::Internal, true),
    field("stage", FieldKind::Text, Sensitivity::Internal, true),
    field("stage_position", FieldKind::Int, Sensitivity::Internal, true),
    field("ended_here", FieldKind::Bool, Sensitivity::Internal, false),
    field("offer_status", FieldKind::Text, Sensitivity::Internal, true),
    field("offer_sent_on", FieldKind::Date, Sensitivity::Internal, true),
];

const PERFORMANCE_GOAL_FIELDS: [FieldSpec; 13] = person_fields![
    field("cycle_id", FieldKind::Int, Sensitivity::Internal, false),
    field("cycle", FieldKind::Text, Sensitivity::Internal, false),
    field("starts_on", FieldKind::Date, Sensitivity::Internal, false),
    field("ends_on", FieldKind::Date, Sensitivity::Internal, false),
    field("plan_status", FieldKind::Text, Sensitivity::Confidential, false),
    field("goals", FieldKind::Int, Sensitivity::Confidential, false),
    field("achieved", FieldKind::Int, Sensitivity::Confidential, false),
];

const PERFORMANCE_REVIEW_FIELDS: [FieldSpec; 12] = person_fields![
    field("cycle_id", FieldKind::Int, Sensitivity::Internal, false),
    field("cycle", FieldKind::Text, Sensitivity::Internal, false),
    field("starts_on", FieldKind::Date, Sensitivity::Internal, false),
    field("ends_on", FieldKind::Date, Sensitivity::Internal, false),
    field("assigned", FieldKind::Int, Sensitivity::Confidential, false),
    field("sent", FieldKind::Int, Sensitivity::Confidential, false),
];

const PERFORMANCE_RESULT_FIELDS: [FieldSpec; 13] = person_fields![
    field("cycle_id", FieldKind::Int, Sensitivity::Internal, false),
    field("cycle", FieldKind::Text, Sensitivity::Internal, false),
    field("starts_on", FieldKind::Date, Sensitivity::Internal, false),
    field("ends_on", FieldKind::Date, Sensitivity::Internal, false),
    field("score_hundredths", FieldKind::Int, Sensitivity::Sensitive, false),
    field("box_number", FieldKind::Int, Sensitivity::Sensitive, true),
    field("version", FieldKind::Int, Sensitivity::Internal, false),
];

const LMS_ENROLLMENT_FIELDS: [FieldSpec; 16] = person_fields![
    field("course_id", FieldKind::Int, Sensitivity::Internal, false),
    field("course", FieldKind::Text, Sensitivity::Internal, false),
    field("assigned_on", FieldKind::Date, Sensitivity::Confidential, false),
    field("due_on", FieldKind::Date, Sensitivity::Confidential, true),
    field("completed_on", FieldKind::Date, Sensitivity::Confidential, true),
    field("status", FieldKind::Text, Sensitivity::Confidential, false),
    field("left", FieldKind::Bool, Sensitivity::Confidential, false),
    field("seconds", FieldKind::Int, Sensitivity::Internal, false),
    field("score", FieldKind::Int, Sensitivity::Confidential, true),
    field("attempts", FieldKind::Int, Sensitivity::Confidential, false),
];

/// What each locked payroll period came to, from the snapshot that was locked; never a simulation.
pub const PAYROLL_PERIODS: DatasetSpec = DatasetSpec {
    key: "payroll.period_figures",
    grain: "satu baris per periode payroll yang terkunci",
    fields: &PAYROLL_PERIOD_FIELDS,
    floor: Audience::Company,
    max_rows: ROW_LIMIT,
};

/// What each person was paid in each locked period, as sums of the snapshot's lines. Base pay is not
/// here. A person's pay is the company's to see, so no narrower view reads it.
pub const PAYROLL_PEOPLE: DatasetSpec = DatasetSpec {
    key: "payroll.person_figures",
    grain: "satu baris per karyawan per periode payroll yang terkunci",
    fields: &PAYROLL_PERSON_FIELDS,
    floor: Audience::Company,
    max_rows: ROW_LIMIT,
};

/// The requisitions that were opened. No employee is its grain, so it is the company's alone.
pub const ATS_REQUISITIONS: DatasetSpec = DatasetSpec {
    key: "ats.requisitions",
    grain: "satu baris per permintaan tenaga kerja yang dibuka",
    fields: &ATS_REQUISITION_FIELDS,
    floor: Audience::Company,
    max_rows: ROW_LIMIT,
};

/// Where applications stood, with no candidate named, counted or reached.
pub const ATS_PIPELINE: DatasetSpec = DatasetSpec {
    key: "ats.pipeline",
    grain: "satu baris per lamaran per tahap yang dilalui",
    fields: &ATS_PIPELINE_FIELDS,
    floor: Audience::Company,
    max_rows: ROW_LIMIT,
};

/// Where each person's goals stand in each cycle that began.
pub const PERFORMANCE_GOALS: DatasetSpec = DatasetSpec {
    key: "performance.goal_progress",
    grain: "satu baris per peserta per siklus",
    fields: &PERFORMANCE_GOAL_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// How many reviews were asked about each person, and how many were sent; not what they say.
pub const PERFORMANCE_REVIEWS: DatasetSpec = DatasetSpec {
    key: "performance.review_progress",
    grain: "satu baris per orang yang dinilai per siklus",
    fields: &PERFORMANCE_REVIEW_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// The scores of cycles that were published, and of no other.
pub const PERFORMANCE_RESULTS: DatasetSpec = DatasetSpec {
    key: "performance.results",
    grain: "satu baris per karyawan per siklus yang sudah terbit",
    fields: &PERFORMANCE_RESULT_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

/// The latest round of each course each person was given.
pub const LMS_ENROLLMENTS: DatasetSpec = DatasetSpec {
    key: "lms.enrollments",
    grain: "satu baris per karyawan per kursus",
    fields: &LMS_ENROLLMENT_FIELDS,
    floor: Audience::Own,
    max_rows: ROW_LIMIT,
};

const DATASETS: [DatasetSpec; 14] = [
    EMPLOYEES_ROSTER,
    EMPLOYEES_MOVEMENTS,
    ATTENDANCE_MONTHLY,
    LEAVE_BALANCES,
    LEAVE_REQUESTS,
    OVERTIME_MONTHLY,
    PAYROLL_PERIODS,
    PAYROLL_PEOPLE,
    ATS_REQUISITIONS,
    ATS_PIPELINE,
    PERFORMANCE_GOALS,
    PERFORMANCE_REVIEWS,
    PERFORMANCE_RESULTS,
    LMS_ENROLLMENTS,
];

pub const fn datasets() -> &'static [DatasetSpec] {
    &DATASETS
}

pub fn dataset(key: &str) -> Option<&'static DatasetSpec> {
    DATASETS.iter().find(|spec| spec.key == key)
}

/// A row, by field name.
#[derive(Clone, Debug, PartialEq)]
pub struct Row(BTreeMap<&'static str, Value>);

impl Row {
    pub fn new(cells: impl IntoIterator<Item = (&'static str, Value)>) -> Self {
        Self(cells.into_iter().collect())
    }

    #[must_use]
    pub fn with(mut self, name: &'static str, value: Value) -> Self {
        self.0.insert(name, value);

        self
    }

    #[must_use]
    pub fn with_all(mut self, cells: impl IntoIterator<Item = (&'static str, Value)>) -> Self {
        self.0.extend(cells);

        self
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.keys().copied()
    }

    pub fn int(&self, name: &str) -> Option<i64> {
        match self.get(name)? {
            Value::Int(number) => Some(*number),
            _ => None,
        }
    }

    pub fn money(&self, name: &str) -> Option<i64> {
        match self.get(name)? {
            Value::Money(rupiah) => Some(*rupiah),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn date(&self, name: &str) -> Option<Date> {
        match self.get(name)? {
            Value::Date(date) => Some(*date),
            _ => None,
        }
    }
}

/// The days a reading covers, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Period {
    pub from: Date,
    pub to: Date,
}

/// What a reader may narrow a reading by.
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Equals(Value),
    OneOf(Vec<Value>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub field: String,
    pub condition: Condition,
}

impl Filter {
    pub fn new(field: &str, condition: Condition) -> Self {
        Self {
            field: field.to_owned(),
            condition,
        }
    }

    /// Whether the field is one the dataset offers and the values are of its kind.
    pub fn check(&self, spec: &DatasetSpec) -> Result<(), AnalyticsRefusal> {
        let field = spec.field(&self.field).ok_or(AnalyticsRefusal::UnknownField)?;
        let wanted: &[Value] = match &self.condition {
            Condition::Equals(value) => std::slice::from_ref(value),
            Condition::OneOf(values) => values,
        };

        if wanted.iter().all(|value| value.fits(field.kind)) {
            Ok(())
        } else {
            Err(AnalyticsRefusal::BadFilter)
        }
    }

    pub fn passes(&self, row: &Row) -> bool {
        let found = row.get(&self.field).unwrap_or(&Value::Null);

        match &self.condition {
            Condition::Equals(value) => found == value,
            Condition::OneOf(values) => values.contains(found),
        }
    }
}

/// What is asked of a dataset: the period, and the filters that narrow it.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedQuery {
    pub period: Period,
    pub filters: Vec<Filter>,
}

impl FeedQuery {
    pub const fn new(period: Period) -> Self {
        Self {
            period,
            filters: Vec::new(),
        }
    }

    #[must_use]
    pub fn with(mut self, filter: Filter) -> Self {
        self.filters.push(filter);

        self
    }
}

/// What a feed answers: the rows, and when they were read.
#[derive(Clone, Debug)]
pub struct Feed {
    pub rows: Vec<Row>,
    pub as_of: Timestamp,
}
