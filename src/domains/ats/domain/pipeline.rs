//! The stages of one requisition, the candidates going through them, and what happened on the way.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum StageKind {
    /// On the way: may be renamed, reordered and removed.
    Active,
    Hired,
    Rejected,
}

#[derive(Clone, Debug)]
pub struct Stage {
    pub id: u64,
    pub requisition_id: u64,
    pub name: String,
    pub position: u32,
    pub kind: StageKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationStatus {
    Active,
    /// In the hired stage. Becoming an employee is the conversion's to do.
    Hired,
    Rejected,
    /// The candidate left the process; the card keeps the stage they left from.
    Withdrawn,
}

impl ApplicationStatus {
    /// Whether the candidate is still being considered.
    pub const fn runs(self) -> bool {
        matches!(self, Self::Active | Self::Hired)
    }
}

/// One candidate for one requisition.
#[derive(Clone, Debug)]
pub struct Application {
    pub id: u64,
    pub candidate_id: u64,
    pub requisition_id: u64,
    pub stage_id: u64,
    pub status: ApplicationStatus,
    /// Goes up with every change, so that a card moved by someone else is not moved again.
    pub version: u32,
    /// When it came to stand as it does.
    pub changed_at: Timestamp,
    pub created_at: Timestamp,
}

#[derive(Clone, Copy, Debug)]
pub struct NewApplication {
    pub candidate_id: u64,
    pub requisition_id: u64,
    pub stage_id: u64,
    pub at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum HistoryEvent {
    Added,
    Moved,
    Withdrawn,
    /// Taken up again after it ended.
    Reapplied,
    /// Two records of one person had applied for the same requisition and were made one.
    Merged,
}

/// One line of an application's history, with the names the stages had at the time.
#[derive(Clone, Debug)]
pub struct StageChange {
    pub id: u64,
    pub application_id: u64,
    pub event: HistoryEvent,
    pub from_stage_name: Option<String>,
    pub to_stage_id: u64,
    pub to_stage_name: String,
    pub by_sub: String,
    pub reason: Option<String>,
    pub at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct NewStageChange {
    pub application_id: u64,
    pub event: HistoryEvent,
    pub from_stage_name: Option<String>,
    pub to_stage_id: u64,
    pub to_stage_name: String,
    pub by_sub: String,
    pub reason: Option<String>,
    pub at: Timestamp,
}
