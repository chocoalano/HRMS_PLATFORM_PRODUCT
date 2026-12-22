//! What a use case is asked to do.

use laravel::time::civil::Date;

use crate::domains::ats::domain::{
    CandidateDetails, CandidateSource, ConsentMethod, DataRequestKind, Details, OfferTerms, TemplateItem,
};
use crate::domains::employees::{EmployeeDetails, EmploymentType};

/// A new request. `client_key` is what the form was opened with.
#[derive(Clone, Debug)]
pub struct Drafting {
    pub details: Details,
    pub client_key: Option<String>,
}

/// The fields of recruitment forms that are never kept in the session when a form is refused: what
/// was typed there is about a person, and old input is stored in clear. `reason` and `note` carry the
/// reason for moving a candidate and what an interviewer thought of them, `salary` what they are
/// offered.
pub const CANDIDATE_FIELDS: [&str; 9] = [
    "full_name",
    "email",
    "phone",
    "birth_date",
    "source_note",
    "q",
    "reason",
    "note",
    "salary",
];

/// What may be done to a requisition once it is agreed to, or to take it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    Open,
    Hold,
    Resume,
    Close { reason: String },
    Cancel,
    Headcount { headcount: u32 },
}

/// A file as it came in. What it is, the use case reads from the contents.
pub struct Upload {
    /// What the browser called it, which is not to be trusted.
    pub name: String,
    pub contents: Vec<u8>,
}

/// A consent someone of the company says was obtained.
pub struct Consenting {
    pub method: ConsentMethod,
    pub obtained_on: Date,
    pub evidence: Option<Upload>,
}

/// A new candidate. `client_key` is what the form was opened with.
pub struct Registration {
    pub details: CandidateDetails,
    pub consent: Consenting,
    pub client_key: Option<String>,
    /// The person was told it looks like a record there is, and says it is someone else.
    pub allow_duplicate: bool,
}

/// An offer as the form writes it. `client_key` is what the form was opened with.
#[derive(Clone, Debug)]
pub struct Writing {
    pub terms: OfferTerms,
    pub client_key: Option<String>,
}

/// What the candidate said, as staff record it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted,
    Declined,
    NoResponse,
}

/// How a hired candidate is to become an employee.
pub enum Becoming {
    /// A new record, with these details; its status follows from the first day.
    Created {
        details: Box<EmployeeDetails>,
        employment_type: EmploymentType,
        contract_end: Option<Date>,
        nik: Option<String>,
        /// HR says to make a new record though someone who left has these details.
        confirm_former: bool,
    },
    /// They are on record already, and that record is left as it is.
    Linked { employee_id: u64 },
}

/// What HR sends to convert an application.
pub struct Converting {
    pub becoming: Becoming,
    pub start_date: Date,
    /// The basic pay from the first day, when one is to be kept.
    pub salary: Option<i64>,
    /// HR says the pay goes to payroll now; otherwise it becomes a task.
    pub record_salary: bool,
    /// Keeps the CV among the employee's papers. Otherwise it stays with the candidate until the time
    /// their record is kept is over.
    pub keep_cv: bool,
    /// HR says to go on though no offer was accepted.
    pub confirm_no_offer: bool,
}

/// What, of another domain's, whoever converts may do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rights {
    /// May set pay.
    pub payroll: bool,
    /// May see and write identity numbers and papers.
    pub sensitive: bool,
}

/// A template as HR saves it.
pub struct Templating {
    pub id: Option<u64>,
    pub department_id: Option<u64>,
    pub name: String,
    pub items: Vec<TemplateItem>,
}

/// What a candidate asked to have removed, as staff write it down.
pub struct Requesting {
    pub kind: DataRequestKind,
    /// How they said it.
    pub method: ConsentMethod,
    pub received_on: Date,
}

/// Where a requisition was published.
pub struct Posting {
    pub channel: String,
    pub link: Option<String>,
    pub posted_on: Date,
    pub client_key: Option<String>,
}

/// What a source cost.
pub struct Spending {
    pub source: CandidateSource,
    pub amount: i64,
    pub spent_on: Date,
    pub note: String,
    pub client_key: Option<String>,
}
