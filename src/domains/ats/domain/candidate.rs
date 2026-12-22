//! Someone who may be hired: what is kept of them, and the consent that allows keeping it.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CandidateStatus {
    Active,
    Hired,
    Rejected,
    Withdrawn,
    /// Nothing of the person is left: purged, or folded into another record.
    Anonymized,
}

impl CandidateStatus {
    pub const ALL: [Self; 5] = [
        Self::Active,
        Self::Hired,
        Self::Rejected,
        Self::Withdrawn,
        Self::Anonymized,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Hired => "hired",
            Self::Rejected => "rejected",
            Self::Withdrawn => "withdrawn",
            Self::Anonymized => "anonymized",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == word)
    }
}

/// Where the candidate came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CandidateSource {
    Referral,
    JobBoard,
    Agency,
    WalkIn,
    CareerEvent,
    Internal,
    Other,
}

impl CandidateSource {
    pub const ALL: [Self; 7] = [
        Self::Referral,
        Self::JobBoard,
        Self::Agency,
        Self::WalkIn,
        Self::CareerEvent,
        Self::Internal,
        Self::Other,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Referral => "referral",
            Self::JobBoard => "job_board",
            Self::Agency => "agency",
            Self::WalkIn => "walk_in",
            Self::CareerEvent => "career_event",
            Self::Internal => "internal",
            Self::Other => "other",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.as_str() == word)
    }
}

/// How a consent was obtained. There is no surface for the candidate, so a person of the company
/// records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConsentMethod {
    Written,
    Email,
    Verbal,
    UploadedForm,
}

impl ConsentMethod {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "written" => Some(Self::Written),
            "email" => Some(Self::Email),
            "verbal" => Some(Self::Verbal),
            "uploaded_form" => Some(Self::UploadedForm),
            _ => None,
        }
    }
}

/// What the form says of a candidate. Once through `prepare`, the contacts are in their one form.
#[derive(Clone, PartialEq, Eq)]
pub struct CandidateDetails {
    pub full_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub birth_date: Option<Date>,
    pub source: CandidateSource,
    pub source_note: String,
}

impl CandidateDetails {
    /// What tells this person from another.
    pub fn identity(&self) -> Identity {
        Identity {
            name: self.full_name.clone(),
            email: self.email.clone(),
            phone: self.phone.clone(),
            birth_date: self.birth_date,
        }
    }
}

/// Personal data stays out of logs and panic messages.
impl std::fmt::Debug for CandidateDetails {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CandidateDetails([redacted])")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub birth_date: Option<Date>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Identity([redacted])")
    }
}

/// What two records have in common that says they may be one person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Match {
    Email,
    Phone,
    #[serde(rename = "name_birth")]
    NameAndBirth,
}

/// The CV kept of a candidate. The bytes are sealed in the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cv {
    pub path: String,
    /// Made from the uploaded name, safe to offer back.
    pub name: String,
    pub mime: String,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub id: u64,
    pub details: CandidateDetails,
    pub cv: Option<Cv>,
    /// A CV with no way to reach them in it, for those who interview.
    pub shared_cv: Option<Cv>,
    /// The day their files and free text were removed, while nothing was added since.
    pub purged_on: Option<Date>,
    pub status: CandidateStatus,
    pub talent_pool: bool,
    /// When the clock of how long the record is kept started.
    pub closed_on: Option<Date>,
    /// The record this one was folded into, which leaves nothing of the person here.
    pub merged_into_id: Option<u64>,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct NewCandidate {
    pub details: CandidateDetails,
    pub client_key: Option<String>,
    pub created_by_sub: String,
}

/// The days a consent holds for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsentTerm {
    pub obtained_on: Date,
    pub expires_on: Date,
}

/// The evidence kept beside a consent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub path: String,
    pub mime: String,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct Consent {
    pub id: u64,
    pub candidate_id: u64,
    /// Which wording of the consent text they agreed to.
    pub text_version: String,
    pub method: ConsentMethod,
    pub term: ConsentTerm,
    pub evidence: Option<Evidence>,
    /// Taken back by a request that waits or was carried out.
    pub withdrawn: bool,
    pub recorded_by_sub: String,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct NewConsent {
    pub text_version: String,
    pub method: ConsentMethod,
    pub term: ConsentTerm,
    pub evidence: Option<Evidence>,
    pub recorded_by_sub: String,
}

/// What a list is narrowed to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CandidateFilter {
    pub source: Option<CandidateSource>,
    pub status: Option<CandidateStatus>,
    pub talent_pool: Option<bool>,
}

/// What someone looking for a candidate typed, and what of it could be an email or a phone number.
#[derive(Clone)]
pub struct Search {
    pub text: String,
    pub email: Option<String>,
    pub phone: Option<String>,
}

impl std::fmt::Debug for Search {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Search([redacted])")
    }
}
