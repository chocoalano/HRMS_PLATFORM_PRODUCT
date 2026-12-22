//! What happens from a hired candidate to their first days: the record of the conversion, the
//! templates of what has to be ready, and the tasks made from them.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

/// Whose work a task is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskGroup {
    Hr,
    It,
    Ga,
    /// The new employee.
    Employee,
    Manager,
}

impl TaskGroup {
    pub const ALL: [Self; 5] = [Self::Hr, Self::It, Self::Ga, Self::Employee, Self::Manager];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hr => "hr",
            Self::It => "it",
            Self::Ga => "ga",
            Self::Employee => "employee",
            Self::Manager => "manager",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.as_str() == word)
    }
}

/// What a task gets ready, which is what the first-day board is read by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Email,
    Laptop,
    AccessCard,
    Documents,
    Orientation,
    Profile,
    Salary,
    Other,
}

impl TaskKind {
    pub const ALL: [Self; 8] = [
        Self::Email,
        Self::Laptop,
        Self::AccessCard,
        Self::Documents,
        Self::Orientation,
        Self::Profile,
        Self::Salary,
        Self::Other,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Email => "email",
            Self::Laptop => "laptop",
            Self::AccessCard => "access_card",
            Self::Documents => "documents",
            Self::Orientation => "orientation",
            Self::Profile => "profile",
            Self::Salary => "salary",
            Self::Other => "other",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == word)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Open,
    Done,
}

/// One line of a template. `depends_on` names other lines of the same template by their place in it,
/// from 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateItem {
    pub title: String,
    pub group: TaskGroup,
    pub kind: TaskKind,
    /// Days from the first day of work; negative is before it.
    pub due_days: i32,
    /// Who does it, for the groups the template can say it of.
    pub owner_employee_id: Option<u64>,
    pub requires_evidence: bool,
    pub depends_on: Vec<u32>,
}

/// The tasks a new employee of a department starts with; of no department, the usual ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    /// None for the built-in one, which nobody has saved.
    pub id: Option<u64>,
    pub department_id: Option<u64>,
    pub name: String,
    pub items: Vec<TemplateItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConversionMode {
    /// A new employee record was made.
    Created,
    /// The candidate turned out to have one, which was left as it was.
    Linked,
}

impl ConversionMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Linked => "linked",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "created" => Some(Self::Created),
            "linked" => Some(Self::Linked),
            _ => None,
        }
    }
}

/// That an application became an employee.
#[derive(Clone, Debug)]
pub struct Conversion {
    pub id: u64,
    pub application_id: u64,
    pub candidate_id: u64,
    pub requisition_id: u64,
    pub employee_id: u64,
    pub mode: ConversionMode,
    pub start_date: Date,
    pub converted_by_sub: String,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct NewConversion {
    pub application_id: u64,
    pub candidate_id: u64,
    pub requisition_id: u64,
    pub employee_id: u64,
    pub mode: ConversionMode,
    pub start_date: Date,
    pub converted_by_sub: String,
}

/// A file handed in to show a task was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskEvidence {
    pub path: String,
    pub name: String,
    pub mime: String,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub id: u64,
    pub conversion_id: u64,
    /// The new employee it gets ready for.
    pub employee_id: u64,
    pub position: u32,
    pub title: String,
    pub group: TaskGroup,
    pub kind: TaskKind,
    pub due_on: Date,
    pub owner_employee_id: Option<u64>,
    pub requires_evidence: bool,
    /// The ids of the tasks that have to be done first.
    pub depends_on: Vec<u64>,
    pub status: TaskStatus,
    pub note: Option<String>,
    /// The pay a salary task is to enter, when payroll could not be told it.
    pub amount: Option<i64>,
    pub evidence: Option<TaskEvidence>,
    pub done_by_sub: Option<String>,
    pub done_at: Option<Timestamp>,
    pub reminded_on: Option<Date>,
    pub escalated_on: Option<Date>,
}

#[derive(Clone, Debug)]
pub struct NewTask {
    pub conversion_id: u64,
    pub employee_id: u64,
    pub position: u32,
    pub title: String,
    pub group: TaskGroup,
    pub kind: TaskKind,
    pub due_on: Date,
    pub owner_employee_id: Option<u64>,
    pub requires_evidence: bool,
    /// The places, from 1, of the tasks of the same conversion that have to be done first.
    pub depends_on: Vec<u32>,
    pub amount: Option<i64>,
}

/// What is written when a task is done.
#[derive(Clone, Debug)]
pub struct Completion {
    pub note: Option<String>,
    pub evidence: Option<TaskEvidence>,
    pub done_by_sub: String,
    pub done_at: Timestamp,
}

/// How far one thing of the first day is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Readiness {
    /// Nothing was asked for it.
    Missing,
    Open,
    Late,
    Done,
}

/// What a task is due a word about today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskNotice {
    /// Its owner, the day before it is due.
    Remind,
    /// Its owner and recruitment's keepers, once it is late.
    Escalate,
}

/// What an employee record is compared by, to tell whether a candidate is already one.
#[derive(Clone, Debug)]
pub struct EmployeeContact {
    pub id: u64,
    pub email: Option<String>,
    pub phone: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SameAs {
    Nik,
    Email,
    Phone,
}
