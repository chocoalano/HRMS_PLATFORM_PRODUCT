//! What is kept about a change.

use serde_json::Value;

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
