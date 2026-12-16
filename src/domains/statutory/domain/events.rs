//! What is kept about a change. Amounts stay in the rows, not in the trail.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    RatesAdded,
    DefaultsLoaded,
    SettingsSaved,
    EmployeeSaved,
    ThrAdded,
    ThrRemoved,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RatesAdded => "statutory.rates_added",
            Self::DefaultsLoaded => "statutory.defaults_loaded",
            Self::SettingsSaved => "statutory.settings_saved",
            Self::EmployeeSaved => "statutory.employee_saved",
            Self::ThrAdded => "statutory.thr_added",
            Self::ThrRemoved => "statutory.thr_removed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
