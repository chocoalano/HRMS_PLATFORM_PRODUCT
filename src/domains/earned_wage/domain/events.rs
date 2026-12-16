//! What is kept about a change. Amounts stay in the withdrawal rows, not in the trail, except where
//! the sum is the point; nothing here is secret.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    PolicySaved,
    ConsentGiven,
    Requested,
    Paid,
    Failed,
    Unknown,
    StatusChecked,
    Confirmed,
    Closed,
    Repaid,
    RepaymentReversed,
    RepaymentPostponed,
    RepaymentWaived,
    ExposureExported,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PolicySaved => "earned_wage.policy_saved",
            Self::ConsentGiven => "earned_wage.consent_given",
            Self::Requested => "earned_wage.requested",
            Self::Paid => "earned_wage.paid",
            Self::Failed => "earned_wage.failed",
            Self::Unknown => "earned_wage.unknown",
            Self::StatusChecked => "earned_wage.status_checked",
            Self::Confirmed => "earned_wage.confirmed",
            Self::Closed => "earned_wage.closed",
            Self::Repaid => "earned_wage.repaid",
            Self::RepaymentReversed => "earned_wage.repayment_reversed",
            Self::RepaymentPostponed => "earned_wage.repayment_postponed",
            Self::RepaymentWaived => "earned_wage.repayment_waived",
            Self::ExposureExported => "earned_wage.exposure_exported",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
