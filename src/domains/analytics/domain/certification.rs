//! What a tenant decided about a metric, and what follows for showing and exporting it. Certifying
//! is bound to a version: when the code raises the version, the metric is a draft again.

use laravel::time::Timestamp;

use super::errors::AnalyticsRefusal;
use super::metrics::{MetricClass, MetricDefinition, MetricKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertState {
    Draft,
    Certified,
    Retired,
}

impl CertState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Certified => "certified",
            Self::Retired => "retired",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Draft, Self::Certified, Self::Retired]
            .into_iter()
            .find(|state| state.as_str() == text)
    }
}

/// The one row a tenant keeps of a metric: the version it was last certified at, and who answers for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Certification {
    pub key: MetricKey,
    pub version: u32,
    pub state: CertState,
    pub owner_sub: Option<String>,
    pub certified_by_sub: Option<String>,
    pub certified_at: Option<Timestamp>,
    /// What the figure was checked against. Never written to the audit trail.
    pub validation_note: String,
}

/// How a figure is put before people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Certified at the version in force.
    Official,
    /// Shown, labelled "Belum tersertifikasi".
    Unofficial,
    /// Not shown as a figure at all.
    Hidden,
}

/// Where the metric stands in the tenant now. A certification of an older version counts for nothing.
pub fn effective_state(definition: &MetricDefinition, kept: Option<&Certification>) -> CertState {
    match kept {
        Some(row) if row.state == CertState::Retired => CertState::Retired,
        Some(row) if row.state == CertState::Certified && row.version == definition.version => CertState::Certified,
        _ => CertState::Draft,
    }
}

pub fn is_official(definition: &MetricDefinition, kept: Option<&Certification>) -> bool {
    effective_state(definition, kept) == CertState::Certified
}

/// An operational metric is shown before it is certified, labelled; money and the law are not shown
/// as figures until they are.
pub fn standing(definition: &MetricDefinition, kept: Option<&Certification>) -> Standing {
    match effective_state(definition, kept) {
        CertState::Certified => Standing::Official,
        CertState::Retired => Standing::Hidden,
        CertState::Draft if definition.class == MetricClass::Operational => Standing::Unofficial,
        CertState::Draft => Standing::Hidden,
    }
}

pub fn may_export(definition: &MetricDefinition, kept: Option<&Certification>) -> bool {
    standing(definition, kept) != Standing::Hidden
}

/// The longest note of what a figure was checked against.
pub const NOTE_LENGTH: usize = 500;

/// Owner and certifier are different people. The one who holds `analytics.manage` alone in the tenant
/// may certify what they own, saying why in the note; a larger tenant has someone else to do it.
pub fn may_certify(
    owner: Option<&str>,
    certifier: &str,
    note: &str,
    managers: &[String],
) -> Result<(), AnalyticsRefusal> {
    let Some(owner) = owner else {
        return Err(AnalyticsRefusal::NeedsOwner);
    };
    let alone = managers.len() == 1 && managers[0] == certifier;
    if owner == certifier && !(alone && !note.trim().is_empty()) {
        return Err(AnalyticsRefusal::OwnerIsCertifier);
    }

    Ok(())
}
