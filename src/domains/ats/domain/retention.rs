//! How long a candidate's record is kept, what becomes of it then, and what a candidate asked to
//! have removed.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::{CandidateStatus, ConsentTerm};

/// The longest a company may keep a record, which is what the consent text promises at most.
pub const MAX_RETENTION_MONTHS: u32 = 12;

/// What becomes of a record whose time is over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RetentionMode {
    /// Nothing of the person stays; the dates, source and stages do, so that counts stay right.
    #[default]
    Anonymize,
    /// The record and everything hung on it goes.
    Delete,
}

impl RetentionMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Anonymize => "anonymize",
            Self::Delete => "delete",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "anonymize" => Some(Self::Anonymize),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RetentionSettings {
    pub months: u32,
    pub mode: RetentionMode,
}

impl Default for RetentionSettings {
    fn default() -> Self {
        Self {
            months: MAX_RETENTION_MONTHS,
            mode: RetentionMode::Anonymize,
        }
    }
}

/// What the rules look at to say how long one record is kept.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub status: CandidateStatus,
    pub created_on: Date,
    /// The day they stopped being considered, or were taken on.
    pub closed_on: Option<Date>,
    /// An application of theirs still runs.
    pub running: bool,
    /// The latest consent they have not taken back, and whether it promised no more than its own
    /// term.
    pub consent: Option<(ConsentTerm, bool)>,
    /// Their files and free text were removed, and nothing has been added since.
    pub purged: bool,
    /// A request of theirs waits to be carried out.
    pub asked: bool,
}

/// How a record leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// Someone who was hired: files, free text and notices go, the record stays.
    Purge,
    Anonymize,
    Delete,
}

impl Removal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Purge => "purged",
            Self::Anonymize => "anonymized",
            Self::Delete => "deleted",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DataRequestKind {
    /// They take their consent back.
    Withdrawal,
    /// They ask for their data to be erased.
    Erasure,
}

impl DataRequestKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Withdrawal => "withdrawal",
            Self::Erasure => "erasure",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "withdrawal" => Some(Self::Withdrawal),
            "erasure" => Some(Self::Erasure),
            _ => None,
        }
    }
}

/// What a candidate asked, as a person of the company wrote it down.
#[derive(Clone, Debug)]
pub struct DataRequest {
    pub id: u64,
    pub candidate_id: u64,
    pub kind: DataRequestKind,
    pub method: super::ConsentMethod,
    pub received_on: Date,
    pub recorded_by_sub: String,
    pub cancelled_at: Option<Timestamp>,
    pub fulfilled_at: Option<Timestamp>,
}

impl DataRequest {
    /// Whether it still waits to be carried out.
    pub fn waits(&self) -> bool {
        self.cancelled_at.is_none() && self.fulfilled_at.is_none()
    }
}

#[derive(Clone, Debug)]
pub struct NewDataRequest {
    pub candidate_id: u64,
    pub kind: DataRequestKind,
    pub method: super::ConsentMethod,
    pub received_on: Date,
    pub recorded_by_sub: String,
}
