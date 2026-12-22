//! Rows to what the domain works with.

use super::records;
use crate::domains::analytics::domain::anomaly::{Finding, Rule, Severity, Status};
use crate::domains::analytics::domain::report::{Definition, ReportSpec, Version, Visibility};
use crate::domains::analytics::domain::run::{Run, RunKind, RunStatus};
use crate::domains::analytics::domain::{CertState, Certification, MetricKey, Settings};

/// `None` for the row of a metric the code no longer has, or of a state it does not know.
pub fn certification(row: records::AnalyticsMetricCertification) -> Option<Certification> {
    Some(Certification {
        key: MetricKey::parse(&row.metric_key)?,
        version: u32::try_from(row.version).unwrap_or(1),
        state: CertState::parse(&row.state)?,
        owner_sub: row.owner_sub,
        certified_by_sub: row.certified_by_sub,
        certified_at: row.certified_at,
        validation_note: row.validation_note,
    })
}

impl From<records::AnalyticsSetting> for Settings {
    fn from(row: records::AnalyticsSetting) -> Self {
        let kept = Self::default();

        Self {
            privacy_threshold: u8::try_from(row.privacy_threshold).unwrap_or(kept.privacy_threshold),
            output_retention_days: u8::try_from(row.output_retention_days).unwrap_or(kept.output_retention_days),
            confidential_needs_approval: row.confidential_needs_approval,
        }
    }
}

/// `None` for a row whose visibility the code does not know.
pub fn definition(row: records::AnalyticsReportDefinition) -> Option<Definition> {
    Some(Definition {
        id: row.id,
        public_id: row.public_id,
        name: row.name,
        owner_sub: row.owner_sub,
        visibility: Visibility::parse(&row.visibility)?,
        archived_at: row.archived_at,
        created_at: row.created_at,
    })
}

pub fn version(row: records::AnalyticsReportVersion) -> Version {
    Version {
        version: u32::try_from(row.version).unwrap_or(1),
        spec: ReportSpec {
            dataset: row.dataset,
            fields: row.fields.0,
            filters: row.filters.0,
            group_by: row.group_by.0,
            aggregates: row.aggregates.0,
            order_by: row.order_by.0,
            retain_days: row.retain_days.and_then(|days| u8::try_from(days).ok()),
        },
        created_by_sub: row.created_by_sub,
        created_at: row.created_at,
    }
}

/// `None` for a row whose kind or status the code does not know.
pub fn run(row: records::AnalyticsReportRun) -> Option<Run> {
    Some(Run {
        id: row.id,
        public_id: row.public_id,
        definition_id: row.definition_id,
        report_version: u32::try_from(row.report_version).unwrap_or(1),
        dataset: row.dataset,
        kind: RunKind::parse(&row.kind)?,
        status: RunStatus::parse(&row.status)?,
        requested_by_sub: row.requested_by_sub,
        params: row.params.0,
        effective_scope: row.effective_scope.map(|json| json.0),
        purpose: row.purpose,
        row_count: row.row_count.and_then(|count| u32::try_from(count).ok()),
        as_of: row.as_of,
        lineage: row.lineage.map(|json| json.0),
        certification: row.certification,
        output_file: row.output_file,
        output_expires_at: row.output_expires_at,
        error: row.error,
        correlation_id: row.correlation_id,
        finished_at: row.finished_at,
        created_at: row.created_at,
    })
}

/// `None` for a row whose rule, severity or status the code does not know.
pub fn finding(row: records::AnalyticsAnomalyFinding) -> Option<Finding> {
    Some(Finding {
        id: row.id,
        public_id: row.public_id,
        rule: Rule::parse(&row.rule)?,
        actor_sub: row.actor_sub,
        window_start: row.window_start,
        window_end: row.window_end,
        count: u32::try_from(row.count).unwrap_or_default(),
        severity: Severity::parse(&row.severity)?,
        evidence: row.evidence.0,
        status: Status::parse(&row.status)?,
        handled_by_sub: row.handled_by_sub,
        handled_at: row.handled_at,
        note: row.note,
        detected_at: row.created_at,
    })
}
