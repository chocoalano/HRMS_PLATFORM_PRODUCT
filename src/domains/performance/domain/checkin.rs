//! Progress recorded along the way: numbers, a note and a file that shows it.

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::Decimal;

/// What one measure stood at, with its name as it was then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckinValue {
    pub measure_id: u64,
    pub title: String,
    pub unit: String,
    /// Answered with yes or no.
    pub binary: bool,
    /// In ten-thousandths.
    pub value: i64,
}

impl CheckinValue {
    pub const fn number(&self) -> Decimal {
        Decimal::from_raw(self.value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub path: String,
    pub name: String,
    pub mime: String,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct NewCheckin {
    pub cycle_id: u64,
    pub goal_id: u64,
    pub author_sub: String,
    pub author_employee_id: Option<u64>,
    pub checked_on: Date,
    pub note: String,
    pub values: Vec<CheckinValue>,
    pub evidence: Option<Evidence>,
    pub client_key: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Checkin {
    pub id: u64,
    pub cycle_id: u64,
    pub goal_id: u64,
    pub author_sub: String,
    pub author_employee_id: Option<u64>,
    pub checked_on: Date,
    pub note: String,
    pub values: Vec<CheckinValue>,
    pub evidence: Option<Evidence>,
    pub created_at: Timestamp,
}

/// The kinds of file that are kept as evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Pdf,
    Png,
    Jpeg,
}

impl FileType {
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}
