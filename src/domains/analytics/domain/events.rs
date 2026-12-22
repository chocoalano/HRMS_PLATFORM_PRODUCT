//! What is kept about a change. No figure, and no note, goes in the trail.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    MetricCertified,
    MetricOwnerAssigned,
    MetricRetired,
    SettingsSaved,
    ReportSaved,
    ReportShared,
    ReportArchived,
    ReportRun,
    ReportExportRequested,
    ReportExportApproved,
    ReportExportRejected,
    ReportExportRevoked,
    ReportExportDownloaded,
    ReportExportRefused,
    CorrectionRecorded,
    RetentionSet,
    LegalHoldPlaced,
    LegalHoldReleased,
    AnomalyAcknowledged,
    AnomalyDismissed,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MetricCertified => "analytics.metric_certified",
            Self::MetricOwnerAssigned => "analytics.metric_owner_assigned",
            Self::MetricRetired => "analytics.metric_retired",
            Self::SettingsSaved => "analytics.settings_saved",
            Self::ReportSaved => "analytics.report_saved",
            Self::ReportShared => "analytics.report_shared",
            Self::ReportArchived => "analytics.report_archived",
            Self::ReportRun => "analytics.report_run",
            Self::ReportExportRequested => "analytics.report_export_requested",
            Self::ReportExportApproved => "analytics.report_export_approved",
            Self::ReportExportRejected => "analytics.report_export_rejected",
            Self::ReportExportRevoked => "analytics.report_export_revoked",
            Self::ReportExportDownloaded => "analytics.report_export_downloaded",
            Self::ReportExportRefused => "analytics.report_export_refused",
            Self::CorrectionRecorded => "audit.correction_recorded",
            Self::RetentionSet => "audit.retention_set",
            Self::LegalHoldPlaced => "audit.legal_hold_placed",
            Self::LegalHoldReleased => "audit.legal_hold_released",
            Self::AnomalyAcknowledged => "analytics.anomaly_acknowledged",
            Self::AnomalyDismissed => "analytics.anomaly_dismissed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}

pub const METRIC_CERTIFIED: &str = "hrms.analytics.metric_certified.v1";
pub const REPORT_SAVED: &str = "hrms.analytics.report_saved.v1";
