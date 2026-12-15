//! What is kept about a change. Amounts stay in the salary rows, not in the trail.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    SalaryRecorded,
    SettingsSaved,
    Exported,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SalaryRecorded => "payroll.salary_recorded",
            Self::SettingsSaved => "payroll.settings_saved",
            Self::Exported => "payroll.exported",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
