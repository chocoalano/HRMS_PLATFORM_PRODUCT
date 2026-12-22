//! What is kept about a change.

use serde_json::Value;

/// What the rest of the platform is told: identifiers and the hours, never the reason.
pub const REQUESTED: &str = "hrms.overtime.requested.v1";
pub const APPROVED: &str = "hrms.overtime.approved.v1";
pub const REJECTED: &str = "hrms.overtime.rejected.v1";
pub const CANCELLED: &str = "hrms.overtime.cancelled.v1";

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    RulesSaved,
    Requested,
    Approved,
    Rejected,
    Cancelled,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RulesSaved => "overtime.rules_saved",
            Self::Requested => "overtime.requested",
            Self::Approved => "overtime.approved",
            Self::Rejected => "overtime.rejected",
            Self::Cancelled => "overtime.cancelled",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
