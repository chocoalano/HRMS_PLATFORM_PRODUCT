//! What is kept about a change.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    PolicySaved,
    Requested,
    Approved,
    Rejected,
    Cancelled,
    Disbursed,
    Settled,
    SettledEarly,
    InstallmentPostponed,
    InstallmentWaived,
    DeductionReversed,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PolicySaved => "cash_advance.policy_saved",
            Self::Requested => "cash_advance.requested",
            Self::Approved => "cash_advance.approved",
            Self::Rejected => "cash_advance.rejected",
            Self::Cancelled => "cash_advance.cancelled",
            Self::Disbursed => "cash_advance.disbursed",
            Self::Settled => "cash_advance.settled",
            Self::SettledEarly => "cash_advance.settled_early",
            Self::InstallmentPostponed => "cash_advance.installment_postponed",
            Self::InstallmentWaived => "cash_advance.installment_waived",
            Self::DeductionReversed => "cash_advance.deduction_reversed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
