//! The rows of the tenant tables. Only repositories read and write them in the application.

use laravel::crypt::Encrypted;
use laravel::db;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::domains::employees::domain::Movement;
use crate::domains::employees::domain::{
    AccessStatus, AssetKind, AssetStatus, Decision, DocumentKind, EmployeeStatus, EmploymentType, FieldChange,
    HistorySource, ProfileChange, ProfileRequestState, RowError, Source,
};
use crate::domains::organization::Approval;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

#[model]
pub struct Employee {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_number: String,
    pub full_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub birth_date: Option<Date>,
    pub gender: Option<String>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub hire_date: Option<Date>,
    #[default]
    pub status: EmployeeStatus,
    pub address: Option<String>,
    pub user_id: Option<u64>,
    /// The account HR took off by hand.
    pub unlinked_user_id: Option<u64>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub tenant: BelongsTo<Tenant>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

#[model(table = "employee_access")]
pub struct EmployeeAccess {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub email: String,
    pub sub: Option<String>,
    pub status: AccessStatus,
    pub message: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "employee_identities")]
pub struct EmployeeIdentity {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    #[serde(skip)]
    pub data: Option<Encrypted<Sealed>>,
    /// A keyed hash of the NIK.
    pub nik_index: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What is inside `data`.
#[derive(Clone, Serialize, Deserialize, db::Json)]
pub struct Sealed {
    pub nik: Option<String>,
    pub npwp: Option<String>,
    pub bpjs_health: Option<String>,
    pub bpjs_employment: Option<String>,
    pub ptkp_status: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account: Option<String>,
    pub bank_holder: Option<String>,
}

/// What is inside the `data` of a profile change.
#[derive(Clone, Serialize, Deserialize, db::Json)]
pub struct ProposedChange {
    pub change: ProfileChange,
}

#[model(table = "profile_change_requests")]
pub struct ProfileChangeRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub requested_by_sub: String,
    #[serde(skip)]
    pub data: Option<Encrypted<ProposedChange>>,
    pub evidence_path: Option<String>,
    pub evidence_name: Option<String>,
    pub evidence_mime: Option<String>,
    pub state: ProfileRequestState,
    pub note: Option<String>,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "employment_changes")]
pub struct EmploymentChange {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub employment_type: EmploymentType,
    pub position: Option<String>,
    pub department: Option<String>,
    pub contract_end: Option<Date>,
    pub effective_date: Date,
    pub reason: String,
    pub recorded_by_sub: String,
    pub applied_at: Option<Timestamp>,
    pub cancelled_at: Option<Timestamp>,
    pub cancel_reason: Option<String>,
    #[default]
    pub affects_salary: bool,
    pub document_id: Option<u64>,
    #[default]
    pub never_started: bool,
    #[default]
    pub movement: Movement,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    pub manager_id: Option<u64>,
    #[default]
    pub approval: Approval,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub decision_note: Option<String>,
    pub route_snapshot: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "offboarding_ticks")]
pub struct OffboardingTick {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub item: String,
    pub ticked_by_sub: String,
    pub ticked_by: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "reminders_sent")]
pub struct ReminderSent {
    pub id: u64,
    pub tenant_id: u64,
    pub kind: String,
    pub subject_id: u64,
    pub due_on: Date,
    pub step: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "employee_assets")]
pub struct EmployeeAsset {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub kind: AssetKind,
    pub name: String,
    pub serial: Option<String>,
    pub condition: Option<String>,
    pub handed_over_on: Date,
    pub returned_on: Option<Date>,
    pub return_condition: Option<String>,
    pub company_asset_id: Option<u64>,
    pub recorded_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "employee_documents")]
pub struct EmployeeDocument {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub kind: DocumentKind,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
    pub path: String,
    pub expires_on: Option<Date>,
    pub uploaded_by_sub: String,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "employee_history")]
pub struct EmployeeHistory {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    #[serde(skip)]
    pub changes: Option<Encrypted<Kept>>,
    pub reason: String,
    pub effective_date: Date,
    pub source: HistorySource,
    pub actor_sub: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What is inside `changes`.
#[derive(Clone, Serialize, Deserialize, db::Json)]
pub struct Kept {
    pub changes: Vec<FieldChange>,
}

#[model(table = "company_assets")]
pub struct CompanyAsset {
    pub id: u64,
    pub tenant_id: u64,
    pub code: String,
    pub kind: AssetKind,
    pub name: String,
    pub serial: Option<String>,
    #[default]
    pub status: AssetStatus,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "import_runs")]
pub struct ImportRun {
    pub id: u64,
    pub tenant_id: u64,
    pub file_name: String,
    pub actor_sub: String,
    pub outcome: String,
    #[default]
    pub created: u64,
    #[default]
    pub updated: u64,
    pub errors: db::Json<Vec<RowError>>,
    #[default]
    pub error_count: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "reconciliation_issues")]
pub struct ReconciliationIssue {
    pub id: u64,
    pub tenant_id: u64,
    pub source: Source,
    pub employee_number: String,
    pub field: String,
    pub hrms_value: Option<String>,
    pub source_value: Option<String>,
    pub owner_sub: Option<String>,
    pub due_on: Date,
    pub resolution: Option<String>,
    pub resolved_by_sub: Option<String>,
    pub resolved_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "export_requests")]
pub struct ExportRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub requested_by_sub: String,
    pub purpose: String,
    pub format: String,
    pub status_filter: Option<EmployeeStatus>,
    pub decision: Decision,
    pub decided_by_sub: Option<String>,
    pub expires_at: Option<Timestamp>,
    /// `identity` here; the same table also holds the grants of report exports, which are `report` and
    /// are none of this file's business.
    #[default]
    pub kind: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "document_templates")]
pub struct DocumentTemplate {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub kind: DocumentKind,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "signature_requests")]
pub struct SignatureRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub title: String,
    pub kind: DocumentKind,
    #[serde(skip)]
    pub letter: Option<Encrypted<Letter>>,
    pub state: String,
    pub provider: String,
    pub provider_reference: Option<String>,
    pub requested_by_sub: String,
    pub hr_name: Option<String>,
    pub hr_signed_at: Option<Timestamp>,
    pub viewed_at: Option<Timestamp>,
    pub signer_name: Option<String>,
    pub signed_at: Option<Timestamp>,
    pub declined_at: Option<Timestamp>,
    pub decline_reason: Option<String>,
    pub document_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What is inside `letter`.
#[derive(Clone, Serialize, Deserialize, db::Json)]
pub struct Letter {
    pub body: String,
}

#[model(table = "signature_events")]
pub struct SignatureEvent {
    pub id: u64,
    pub tenant_id: u64,
    pub provider: String,
    pub event_id: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
