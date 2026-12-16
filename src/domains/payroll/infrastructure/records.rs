//! The rows of the payroll tables. Only the repository reads and writes them.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::domains::payroll::domain::{Component, CutoffState, ExceptionKind, ExceptionStatus, SnapshotState};

#[model]
pub struct Salary {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub effective_from: Date,
    pub basic: i64,
    pub fixed_allowance: i64,
    pub variable_allowance: i64,
    pub grade: Option<String>,
    pub recorded_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollSetting {
    pub id: u64,
    pub tenant_id: u64,
    pub cutoff_day: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollCutoff {
    pub id: u64,
    pub tenant_id: u64,
    pub period: String,
    pub version: i32,
    pub state: CutoffState,
    pub from_date: Date,
    pub to_date: Date,
    pub prepared_by_sub: Option<String>,
    pub prepared_at: Option<Timestamp>,
    pub locked_by_sub: Option<String>,
    pub locked_at: Option<Timestamp>,
    pub reopen_reason: Option<String>,
    pub reopened_by_sub: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollSnapshot {
    pub id: u64,
    pub tenant_id: u64,
    pub cutoff_id: u64,
    pub version: i32,
    pub state: SnapshotState,
    pub rule_version: String,
    pub total: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollSnapshotLine {
    pub id: u64,
    pub tenant_id: u64,
    pub snapshot_id: u64,
    pub employee_id: u64,
    pub employee_number: String,
    pub employee_name: String,
    pub component: Component,
    pub amount: i64,
    pub source_type: String,
    pub source_id: Option<u64>,
    pub taxable: bool,
    pub detail: String,
    pub memo: i64,
    pub basis: Option<Json<Value>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollExport {
    pub id: u64,
    pub tenant_id: u64,
    pub cutoff_id: u64,
    pub version: i32,
    pub idempotency_key: String,
    pub contract: String,
    pub checksum: String,
    pub payload: Json<Value>,
    pub created_by_sub: String,
    pub acknowledged_ref: Option<String>,
    pub acknowledged_total: Option<i64>,
    pub acknowledged_by_sub: Option<String>,
    pub acknowledged_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollException {
    pub id: u64,
    pub tenant_id: u64,
    pub cutoff_id: u64,
    pub kind: ExceptionKind,
    pub subject_id: Option<u64>,
    pub employee_id: Option<u64>,
    pub amount: i64,
    pub status: ExceptionStatus,
    pub note: Option<String>,
    pub resolved_by_sub: Option<String>,
    pub resolved_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollSlipView {
    pub id: u64,
    pub tenant_id: u64,
    pub snapshot_id: u64,
    pub employee_id: u64,
    pub viewed_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
