//! The rows of the leave tables. Only the repository reads and writes them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::leave::domain::{Accrual, EntryKind, LeaveStatus, Portion};

#[model]
pub struct LeaveType {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub paid: bool,
    pub has_balance: bool,
    pub half_day: bool,
    pub max_days: Option<i32>,
    pub default_days: i32,
    pub accrual: Accrual,
    pub accrues_from: Option<Date>,
    pub carry_max: Option<i32>,
    pub carry_expiry_month: Option<i32>,
    pub carry_since: Option<Date>,
    pub min_service_months: i32,
    pub needs_attachment: bool,
    /// Separated by commas; empty means every kind of agreement.
    pub employment_types: String,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct LeaveRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub leave_type_id: u64,
    pub starts_on: Date,
    pub ends_on: Date,
    pub half_days: i32,
    pub portion: Option<Portion>,
    pub paid: bool,
    pub has_balance: bool,
    pub reason: String,
    pub attachment_name: Option<String>,
    pub attachment_path: Option<String>,
    pub status: LeaveStatus,
    pub requested_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CollectiveLeaveDay {
    pub id: u64,
    pub tenant_id: u64,
    pub day: Date,
    pub name: String,
    pub leave_type_id: Option<u64>,
    /// Employee ids, separated by commas.
    pub working_ids: String,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct LeaveLedger {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub leave_type_id: u64,
    pub kind: EntryKind,
    pub half_days: i32,
    pub effective_on: Date,
    pub period: Option<String>,
    pub request_id: Option<u64>,
    pub note: Option<String>,
    pub recorded_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
