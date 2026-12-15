//! What is kept about a change.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    RuleSaved,
    Submitted,
    StepApproved,
    Approved,
    Rejected,
    Cancelled,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RuleSaved => "approvals.rule_saved",
            Self::Submitted => "approvals.submitted",
            Self::StepApproved => "approvals.step_approved",
            Self::Approved => "approvals.approved",
            Self::Rejected => "approvals.rejected",
            Self::Cancelled => "approvals.cancelled",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
