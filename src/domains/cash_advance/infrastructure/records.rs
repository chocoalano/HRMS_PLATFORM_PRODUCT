//! The rows of the cash advance tables. Only the repository reads and writes them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::cash_advance::domain::{AdvanceStatus, InstallmentStatus};

#[model]
pub struct CashAdvancePolicy {
    pub id: u64,
    pub tenant_id: u64,
    pub ceiling_months: i32,
    pub max_tenor: i32,
    pub max_open: i32,
    pub min_service_months: i32,
    pub deduction_percent: i32,
    pub interest_bps_per_year: i32,
    pub max_interest_bps: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CashAdvance {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub principal: i64,
    pub tenor: i32,
    pub interest_bps: i32,
    pub interest_total: i64,
    pub reason: String,
    pub status: AdvanceStatus,
    pub requested_by_sub: String,
    pub disbursed_on: Option<Date>,
    pub disbursed_ref: Option<String>,
    pub disbursed_by_sub: Option<String>,
    pub settled_on: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CashAdvanceInstallment {
    pub id: u64,
    pub tenant_id: u64,
    pub advance_id: u64,
    pub number: i32,
    pub period: String,
    pub amount: i64,
    pub principal_part: i64,
    pub interest_part: i64,
    pub status: InstallmentStatus,
    pub cutoff_id: Option<u64>,
    pub note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
