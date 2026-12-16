//! What a use case is asked to do.

use laravel::time::civil::Date;

use crate::domains::ats::domain::{CandidateDetails, ConsentMethod, Details, OfferTerms};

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
