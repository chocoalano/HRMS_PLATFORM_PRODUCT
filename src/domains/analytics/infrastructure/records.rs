//! The rows of the analytics tables. Only the repositories read and write them.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;

use crate::domains::analytics::domain::report::{Aggregation, Order, ReportFilter};
use crate::domains::analytics::domain::run::RunParams;

#[model]
pub struct AnalyticsMetricCertification {
    pub id: u64,
    pub tenant_id: u64,
    pub metric_key: String,
    pub version: i32,
    pub state: String,
    pub owner_sub: Option<String>,
    pub certified_by_sub: Option<String>,
    pub certified_at: Option<Timestamp>,
    pub validation_note: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AnalyticsSetting {
    pub id: u64,
    pub tenant_id: u64,
    pub privacy_threshold: i32,
    pub output_retention_days: i32,
    pub confidential_needs_approval: bool,
    pub anomaly_burst_accesses: Option<i32>,
    pub anomaly_distinct_employees: Option<i32>,
    pub anomaly_refusals: Option<i32>,
    pub anomaly_burst_minutes: Option<i32>,
    pub export_hours_from: Option<i32>,
    pub export_hours_until: Option<i32>,
    pub export_weekend_rest: Option<bool>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AnalyticsReportDefinition {
    pub id: u64,
    pub tenant_id: u64,
    pub public_id: String,
    pub name: String,
    pub owner_sub: String,
    pub visibility: String,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AnalyticsReportVersion {
    pub id: u64,
    pub tenant_id: u64,
    pub definition_id: u64,
    pub version: i32,
    pub dataset: String,
    pub fields: Json<Vec<String>>,
    pub filters: Json<Vec<ReportFilter>>,
    pub group_by: Json<Vec<String>>,
    pub aggregates: Json<Vec<Aggregation>>,
    pub order_by: Json<Vec<Order>>,
    pub retain_days: Option<i32>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AnalyticsReportRun {
    pub id: u64,
    pub tenant_id: u64,
    pub public_id: String,
    pub definition_id: u64,
    pub report_version: i32,
    pub dataset: String,
    pub kind: String,
    pub status: String,
    pub requested_by_sub: String,
    pub params: Json<RunParams>,
    pub effective_scope: Option<Json<serde_json::Value>>,
    pub purpose: Option<String>,
    pub row_count: Option<i32>,
    pub as_of: Option<Timestamp>,
    pub lineage: Option<Json<serde_json::Value>>,
    pub certification: Option<String>,
    pub output_file: Option<String>,
    pub output_expires_at: Option<Timestamp>,
    pub error: Option<String>,
    pub correlation_id: Option<String>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The requests for exports, of which a report's grant is the kind that says `report`. The rows of the
/// file of identity numbers are in the same table and are not read here.
#[model(table = "export_requests")]
pub struct AnalyticsExportRequest {
    pub id: u64,
    pub tenant_id: u64,
    pub requested_by_sub: String,
    pub purpose: String,
    pub format: String,
    pub status_filter: Option<String>,
    pub decision: String,
    pub decided_by_sub: Option<String>,
    pub expires_at: Option<Timestamp>,
    pub kind: String,
    pub report_run_id: Option<u64>,
    pub classification: Option<String>,
    pub watermark: Option<String>,
    #[default]
    pub max_downloads: i32,
    #[default]
    pub download_count: i32,
    pub revoked_at: Option<Timestamp>,
    pub alerted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// How long the rows of a category of the trail are kept.
#[model]
pub struct AuditRetentionRule {
    pub id: u64,
    pub tenant_id: u64,
    pub category: String,
    pub years: i32,
    pub set_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A legal hold. The row says what it holds; releasing it only fills the last four columns.
#[model]
pub struct AuditLegalHold {
    pub id: u64,
    pub tenant_id: u64,
    pub scope_kind: String,
    pub object_kind: Option<String>,
    pub object_id: Option<i64>,
    pub actor_sub: Option<String>,
    pub period_from: Option<Timestamp>,
    pub period_until: Option<Timestamp>,
    pub reason: String,
    pub placed_by_sub: String,
    pub released_by_sub: Option<String>,
    pub released_at: Option<Timestamp>,
    pub release_reason: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A note beside a row of the trail. Never changed, never removed.
#[model]
pub struct AuditCorrection {
    pub id: u64,
    pub tenant_id: u64,
    pub audit_event_id: u64,
    pub kind: String,
    pub reason: String,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What the watch over access found: one rule, one person, one window.
#[model]
pub struct AnalyticsAnomalyFinding {
    pub id: u64,
    pub tenant_id: u64,
    pub public_id: String,
    pub rule: String,
    pub actor_sub: String,
    pub window_start: Timestamp,
    pub window_end: Timestamp,
    pub count: i32,
    pub severity: String,
    pub evidence: Json<Vec<u64>>,
    pub status: String,
    pub handled_by_sub: Option<String>,
    pub handled_at: Option<Timestamp>,
    pub note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
