//! A request for the file of identity numbers, which someone other than the asker approves.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::EmployeeStatus;

/// How long an approval lets the file be taken.
pub const HOURS_TO_DOWNLOAD: i64 = 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    #[default]
    Pending,
    Approved,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestState {
    Pending,
    Approved,
    Rejected,
    /// Approved, and too long ago.
    Expired,
}

/// What is asked for.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub purpose: String,
    /// `xlsx` or `csv`.
    pub format: String,
    pub status: Option<EmployeeStatus>,
}

#[derive(Clone, Debug)]
pub struct IdentityRequest {
    pub id: u64,
    pub requested_by_sub: String,
    pub wanted: Wanted,
    pub decision: Decision,
    pub decided_by_sub: Option<String>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

impl IdentityRequest {
    pub fn state(&self, now: Timestamp) -> RequestState {
        match self.decision {
            Decision::Pending => RequestState::Pending,
            Decision::Rejected => RequestState::Rejected,
            Decision::Approved if self.expires_at.is_some_and(|expires| now <= expires) => RequestState::Approved,
            Decision::Approved => RequestState::Expired,
        }
    }
}
