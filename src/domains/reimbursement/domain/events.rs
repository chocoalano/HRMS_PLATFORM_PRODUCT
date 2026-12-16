//! What is kept about a change.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    CategorySaved,
    CategoryArchived,
    Requested,
    AmountAdjusted,
    Approved,
    Rejected,
    Cancelled,
    Paid,
    PaymentReversed,
    ReceiptViewed,
    ReceiptRead,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CategorySaved => "reimbursement.category_saved",
            Self::CategoryArchived => "reimbursement.category_archived",
            Self::Requested => "reimbursement.requested",
            Self::AmountAdjusted => "reimbursement.amount_adjusted",
            Self::Approved => "reimbursement.approved",
            Self::Rejected => "reimbursement.rejected",
            Self::Cancelled => "reimbursement.cancelled",
            Self::Paid => "reimbursement.paid",
            Self::PaymentReversed => "reimbursement.payment_reversed",
            Self::ReceiptViewed => "reimbursement.receipt_viewed",
            Self::ReceiptRead => "reimbursement.receipt_read",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
