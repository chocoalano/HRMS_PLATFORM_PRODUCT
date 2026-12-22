//! The rows of the recruitment tables. Only the repository reads and writes them.

use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::ats::domain::{
    ApplicationStatus, CandidateSource, CandidateStatus, ConsentMethod, ConversionMode, Criterion, DataRequestKind,
    HiringReason, HistoryEvent, OfferStatus, RequisitionStatus, RetentionMode, Score, StageKind, TaskGroup, TaskKind,
    TaskStatus,
};

#[model]
pub struct AtsRequisition {
    pub id: u64,
    pub tenant_id: u64,
    pub number: String,
    pub title: String,
    pub department_id: Option<u64>,
    pub position_title: String,
    pub headcount: i32,
    pub hired_count: i32,
    pub reason: HiringReason,
    pub reason_note: String,
    pub salary_min: i64,
    pub salary_max: i64,
    pub target_date: Date,
    pub status: RequisitionStatus,
    pub client_key: Option<String>,
    pub requested_by_sub: String,
    pub requested_by_employee_id: u64,
    pub approval_request_id: Option<u64>,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub decision_note: Option<String>,
    pub opened_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    pub close_reason: Option<String>,
    #[default]
    pub filled_while_held: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsCandidate {
    pub id: u64,
    pub tenant_id: u64,
    pub full_name: String,
    #[serde(skip)]
    pub email: Option<Encrypted<String>>,
    /// A keyed hash of the email.
    pub email_hash: Option<String>,
    #[serde(skip)]
    pub phone: Option<Encrypted<String>>,
    /// A keyed hash of the phone number.
    pub phone_hash: Option<String>,
    pub birth_date: Option<Date>,
    pub source: CandidateSource,
    pub source_note: String,
    pub cv_path: Option<String>,
    pub cv_name: Option<String>,
    pub cv_mime: Option<String>,
    pub cv_sha256: Option<String>,
    pub shared_cv_path: Option<String>,
    pub shared_cv_name: Option<String>,
    pub shared_cv_mime: Option<String>,
    pub shared_cv_sha256: Option<String>,
    pub purged_on: Option<Date>,
    pub status: CandidateStatus,
    pub talent_pool: bool,
    pub closed_on: Option<Date>,
    pub merged_into_id: Option<u64>,
    pub client_key: Option<String>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsConsent {
    pub id: u64,
    pub tenant_id: u64,
    pub candidate_id: u64,
    pub text_version: String,
    pub method: ConsentMethod,
    pub obtained_on: Date,
    pub expires_on: Date,
    pub evidence_path: Option<String>,
    pub evidence_mime: Option<String>,
    pub evidence_sha256: Option<String>,
    pub withdrawn_by_request_id: Option<u64>,
    pub recorded_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsStage {
    pub id: u64,
    pub tenant_id: u64,
    pub requisition_id: u64,
    pub name: String,
    pub position: i32,
    pub kind: StageKind,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsApplication {
    pub id: u64,
    pub tenant_id: u64,
    pub candidate_id: u64,
    pub requisition_id: u64,
    pub stage_id: u64,
    pub status: ApplicationStatus,
    pub version: i32,
    pub changed_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "ats_stage_history")]
pub struct AtsStageChange {
    pub id: u64,
    pub tenant_id: u64,
    pub application_id: u64,
    pub event: HistoryEvent,
    pub from_stage_name: Option<String>,
    pub to_stage_id: u64,
    pub to_stage_name: String,
    pub by_sub: String,
    #[serde(skip)]
    pub reason: Option<Encrypted<String>>,
    pub at: Timestamp,
}

#[model]
pub struct AtsInterview {
    pub id: u64,
    pub tenant_id: u64,
    pub application_id: u64,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub place: String,
    pub note: String,
    pub criteria: Json<Vec<Criterion>>,
    pub cancelled_at: Option<Timestamp>,
    pub revision: i32,
    pub client_key: Option<String>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsInterviewer {
    pub id: u64,
    pub tenant_id: u64,
    pub interview_id: u64,
    pub employee_id: u64,
    pub reminded_on: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsScorecard {
    pub id: u64,
    pub tenant_id: u64,
    pub application_id: u64,
    pub interview_id: u64,
    pub evaluator_employee_id: u64,
    pub scores: Json<Vec<Score>>,
    pub total: i32,
    #[serde(skip)]
    pub note: Option<Encrypted<String>>,
    pub submitted_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsOffer {
    pub id: u64,
    pub tenant_id: u64,
    pub application_id: u64,
    pub version: i32,
    pub status: OfferStatus,
    pub job_title: String,
    pub salary: i64,
    pub start_date: Date,
    pub expires_on: Date,
    pub template_id: u64,
    #[serde(skip)]
    pub letter: Option<Encrypted<String>>,
    pub provider: Option<String>,
    pub provider_reference: Option<String>,
    pub approval_request_id: Option<u64>,
    #[serde(skip)]
    pub response_reason: Option<Encrypted<String>>,
    pub created_by_sub: String,
    pub sent_by_sub: Option<String>,
    pub sent_at: Option<Timestamp>,
    pub responded_at: Option<Timestamp>,
    pub reminded_on: Option<Date>,
    pub client_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsConversion {
    pub id: u64,
    pub tenant_id: u64,
    pub application_id: u64,
    pub candidate_id: u64,
    pub requisition_id: u64,
    pub employee_id: u64,
    pub mode: ConversionMode,
    pub start_date: Date,
    pub converted_by_sub: String,
    #[default]
    pub seat_returned_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsOnboardingTemplate {
    pub id: u64,
    pub tenant_id: u64,
    pub department_id: Option<u64>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsOnboardingTemplateItem {
    pub id: u64,
    pub tenant_id: u64,
    pub template_id: u64,
    pub position: i32,
    pub title: String,
    pub task_group: TaskGroup,
    pub kind: TaskKind,
    pub due_days: i32,
    pub owner_employee_id: Option<u64>,
    pub requires_evidence: bool,
    pub depends_on: Json<Vec<u32>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsOnboardingTask {
    pub id: u64,
    pub tenant_id: u64,
    pub conversion_id: u64,
    pub employee_id: u64,
    pub position: i32,
    pub title: String,
    pub task_group: TaskGroup,
    pub kind: TaskKind,
    pub due_on: Date,
    pub owner_employee_id: Option<u64>,
    pub requires_evidence: bool,
    pub depends_on: Json<Vec<u64>>,
    pub status: TaskStatus,
    #[serde(skip)]
    pub note: Option<Encrypted<String>>,
    pub amount: Option<i64>,
    pub evidence_path: Option<String>,
    pub evidence_name: Option<String>,
    pub evidence_mime: Option<String>,
    pub evidence_sha256: Option<String>,
    pub done_by_sub: Option<String>,
    pub done_at: Option<Timestamp>,
    pub reminded_on: Option<Date>,
    pub escalated_on: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "ats_retention_settings")]
pub struct AtsRetentionSettings {
    pub id: u64,
    pub tenant_id: u64,
    pub months: i32,
    pub mode: RetentionMode,
    pub updated_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsDataRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub candidate_id: u64,
    pub kind: DataRequestKind,
    pub method: ConsentMethod,
    pub received_on: Date,
    pub recorded_by_sub: String,
    pub cancelled_at: Option<Timestamp>,
    pub fulfilled_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsChannelPost {
    pub id: u64,
    pub tenant_id: u64,
    pub requisition_id: u64,
    pub channel: String,
    pub link: Option<String>,
    pub posted_on: Date,
    pub created_by_sub: String,
    pub client_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AtsSourceCost {
    pub id: u64,
    pub tenant_id: u64,
    pub source: CandidateSource,
    pub amount: i64,
    pub spent_on: Date,
    pub note: String,
    pub recorded_by_sub: String,
    pub client_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
