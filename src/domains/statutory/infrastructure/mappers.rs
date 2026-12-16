//! Rows to what the domain works with.

use super::records;
use crate::domains::statutory::domain::{Exclusion, Profile, Rate, Residency, Settings, ThrEvent};

impl From<records::StatutorySetting> for Settings {
    fn from(row: records::StatutorySetting) -> Self {
        Self {
            enabled: row.enabled,
            risk_class: u8::try_from(row.risk_class).unwrap_or(1),
        }
    }
}

impl From<records::StatutoryRate> for Rate {
    fn from(row: records::StatutoryRate) -> Self {
        Self {
            id: row.id,
            kind: row.kind,
            code: row.code,
            effective_from: row.effective_from,
            lower: row.lower,
            upper: row.upper,
            value: row.value,
            source: row.source,
            verified: row.verified,
            note: row.note,
        }
    }
}

impl From<records::StatutoryProfile> for Profile {
    fn from(row: records::StatutoryProfile) -> Self {
        Self {
            employee_id: row.employee_id,
            tax_borne: row.tax_borne,
            gross_up: row.gross_up,
            foreign_national: row.foreign_national,
            residency: Residency::parse(&row.tax_residency).unwrap_or_default(),
            domestic_from: row.domestic_from,
            domestic_until: row.domestic_until,
        }
    }
}

impl From<records::StatutoryExclusion> for Exclusion {
    fn from(row: records::StatutoryExclusion) -> Self {
        Self {
            employee_id: row.employee_id,
            kind: row.kind,
            reason: row.reason,
        }
    }
}

impl From<records::ThrEvent> for ThrEvent {
    fn from(row: records::ThrEvent) -> Self {
        Self {
            id: row.id,
            name: row.name,
            holiday_on: row.holiday_on,
            period: row.period,
            created_by_sub: row.created_by_sub,
        }
    }
}
