//! The rows of the organization's tables. Only repositories read and write them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::organization::domain::{Approval, LineKind};

#[model]
pub struct Department {
    pub id: u64,
    pub tenant_id: u64,
    pub code: String,
    pub name: String,
    pub parent_id: Option<u64>,
    pub head_employee_id: Option<u64>,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Position {
    pub id: u64,
    pub tenant_id: u64,
    pub code: String,
    pub title: String,
    pub level: i32,
    pub department_id: Option<u64>,
    pub quota: Option<i32>,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ReportingLine {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub manager_id: Option<u64>,
    pub kind: LineKind,
    pub effective_from: Date,
    pub effective_to: Option<Date>,
    pub reason: String,
    pub recorded_by_sub: String,
    pub approval: Approval,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub decision_note: Option<String>,
    pub prorate: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ApprovalDelegation {
    pub id: u64,
    pub tenant_id: u64,
    pub manager_id: u64,
    pub delegate_id: u64,
    pub starts_on: Date,
    pub ends_on: Date,
    pub reason: String,
    pub created_by_sub: String,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Announcement {
    pub id: u64,
    pub tenant_id: u64,
    pub title: String,
    pub body: String,
    pub audience: String,
    pub branch_id: Option<u64>,
    pub department: Option<String>,
    pub version: i32,
    pub poll_question: Option<String>,
    /// A JSON list of the options.
    pub poll_options: Option<String>,
    pub attachment_path: Option<String>,
    pub attachment_name: Option<String>,
    pub publish_at: Option<Timestamp>,
    pub published_at: Option<Timestamp>,
    pub withdrawn_at: Option<Timestamp>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AnnouncementVote {
    pub id: u64,
    pub tenant_id: u64,
    pub announcement_id: u64,
    pub employee_id: u64,
    pub choice: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AnnouncementRead {
    pub id: u64,
    pub tenant_id: u64,
    pub announcement_id: u64,
    pub employee_id: u64,
    pub version: i32,
    pub read_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
