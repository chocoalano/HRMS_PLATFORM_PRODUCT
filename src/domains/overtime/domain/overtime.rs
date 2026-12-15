//! A stretch of work asked for outside the usual hours.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OvertimeStatus {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct OvertimeRequest {
    pub id: u64,
    pub employee_id: u64,
    pub work_date: Date,
    /// Minutes from midnight. An end at or before the start is on the next day.
    pub start_minute: u16,
    pub end_minute: u16,
    pub reason: String,
    pub status: OvertimeStatus,
    pub requested_by_sub: String,
    pub created_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OvertimeRules {
    /// Positions at this level and above earn no overtime and may not ask (PP 35/2021 article 27).
    pub exempt_from_level: Option<i64>,
}
