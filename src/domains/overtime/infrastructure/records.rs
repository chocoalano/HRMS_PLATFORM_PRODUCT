//! The rows of the overtime tables. Only the repository reads and writes them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::overtime::domain::OvertimeStatus;

#[model]
pub struct OvertimeRule {
    pub id: u64,
    pub tenant_id: u64,
    pub exempt_from_level: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct OvertimeRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub work_date: Date,
    pub start_minute: i32,
    pub end_minute: i32,
    pub reason: String,
    pub status: OvertimeStatus,
    pub requested_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
