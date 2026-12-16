//! The rows of the reimbursement tables. Only the repository reads and writes them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::reimbursement::domain::ClaimStatus;

#[model]
pub struct ReimbursementCategory {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub per_claim: Option<i64>,
    pub per_month: Option<i64>,
    pub per_year: Option<i64>,
    pub needs_receipt: bool,
    pub taxable: bool,
    pub min_service_months: i32,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ReimbursementClaim {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub category_id: u64,
    pub amount: i64,
    pub expense_date: Date,
    pub description: String,
    pub receipt_name: Option<String>,
    pub receipt_path: Option<String>,
    pub receipt_sha256: Option<String>,
    pub status: ClaimStatus,
    pub requested_by_sub: String,
    pub cutoff_id: Option<u64>,
    pub paid_at: Option<Timestamp>,
    pub paid_ref: Option<String>,
    pub paid_by_sub: Option<String>,
    pub approved_amount: Option<i64>,
    pub approval_note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ReimbursementReceiptReading {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub sha256: String,
    pub provider: String,
    pub merchant: Option<String>,
    pub receipt_date: Option<Date>,
    pub total: Option<i64>,
    pub confidence_bps: Option<i32>,
    pub claim_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
