//! What is kept about a change. Amounts stay in the salary rows and the snapshots, not in the trail.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    SalaryRecorded,
    SettingsSaved,
    Exported,
    CutoffPrepared,
    CutoffLocked,
    CutoffExported,
    CutoffAcknowledged,
    ExportMismatched,
    CutoffReopened,
    ExceptionResolved,
    PayslipViewed,
    WithholdingExported,
    /// Hand-overs that had never been sent were queued for the accounting endpoint.
    DeliveriesQueued,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SalaryRecorded => "payroll.salary_recorded",
            Self::SettingsSaved => "payroll.settings_saved",
            Self::Exported => "payroll.exported",
            Self::CutoffPrepared => "payroll.cutoff_prepared",
            Self::CutoffLocked => "payroll.cutoff_locked",
            Self::CutoffExported => "payroll.cutoff_exported",
            Self::CutoffAcknowledged => "payroll.cutoff_acknowledged",
            Self::ExportMismatched => "payroll.export_mismatched",
            Self::CutoffReopened => "payroll.cutoff_reopened",
            Self::ExceptionResolved => "payroll.exception_resolved",
            Self::PayslipViewed => "payroll.payslip_viewed",
            Self::WithholdingExported => "payroll.withholding_exported",
            Self::DeliveriesQueued => "payroll.deliveries_queued",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
