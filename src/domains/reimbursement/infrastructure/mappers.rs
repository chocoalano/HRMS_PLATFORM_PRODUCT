//! Rows to what the domain works with.

use super::records;
use crate::domains::reimbursement::domain::{Category, Claim, ReceiptReading};

impl From<records::ReimbursementCategory> for Category {
    fn from(row: records::ReimbursementCategory) -> Self {
        Self {
            id: row.id,
            name: row.name,
            per_claim: row.per_claim,
            per_month: row.per_month,
            per_year: row.per_year,
            needs_receipt: row.needs_receipt,
            taxable: row.taxable,
            min_service_months: row.min_service_months,
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<records::ReimbursementClaim> for Claim {
    fn from(row: records::ReimbursementClaim) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            category_id: row.category_id,
            amount: row.amount,
            expense_date: row.expense_date,
            description: row.description,
            receipt_name: row.receipt_name,
            receipt_path: row.receipt_path,
            receipt_sha256: row.receipt_sha256,
            status: row.status,
            requested_by_sub: row.requested_by_sub,
            cutoff_id: row.cutoff_id,
            paid_at: row.paid_at,
            paid_ref: row.paid_ref,
            approved_amount: row.approved_amount,
            approval_note: row.approval_note,
            created_at: row.created_at,
        }
    }
}

impl From<records::ReimbursementReceiptReading> for ReceiptReading {
    fn from(row: records::ReimbursementReceiptReading) -> Self {
        Self {
            provider: row.provider,
            merchant: row.merchant,
            date: row.receipt_date,
            total: row.total,
            confidence_bps: row.confidence_bps.and_then(|bps| u16::try_from(bps).ok()),
        }
    }
}
