//! The rows of the approval tables. Only the repository reads and writes them.

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;

use crate::domains::approvals::domain::{Check, OnOverdue, Pool, State, Subject};

#[model]
pub struct ApprovalRule {
    pub id: u64,
    pub tenant_id: u64,
    pub subject: Subject,
    pub levels: i32,
    pub department_head: bool,
    pub hr: bool,
    pub finance: bool,
    pub hours: Option<i32>,
    pub on_overdue: OnOverdue,
    pub version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ApprovalRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub subject: Subject,
    pub subject_id: u64,
    pub employee_id: u64,
    pub requested_by_sub: String,
    pub title: String,
    pub detail: String,
    pub evidence_url: Option<String>,
    pub checks: Option<db::Json<Vec<Check>>>,
    pub adjustable_amount: Option<i64>,
    pub state: State,
    pub rule_version: i32,
    pub hours: Option<i32>,
    pub on_overdue: OnOverdue,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ApprovalStep {
    pub id: u64,
    pub tenant_id: u64,
    pub request_id: u64,
    pub level: i32,
    pub approver_id: Option<u64>,
    pub standing_in_for: Option<u64>,
    pub pool: Option<Pool>,
    pub approved: Option<bool>,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub note: Option<String>,
    pub due_at: Option<Timestamp>,
    pub reminded_at: Option<Timestamp>,
    pub overdue_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
