//! Rows to what the domain works with.

use super::records;
use crate::domains::integrations::domain::incident::{
    Incident, IncidentKind, IncidentStatus, Reference, ReferenceKind, Severity,
};
use crate::domains::integrations::domain::secret_ref::SecretRef;
use crate::domains::integrations::domain::subscription::Subscription;
use crate::domains::integrations::domain::{Delivery, Endpoint, ReaderSettings};
use crate::domains::integrations::domain::{InboxEvent, InboxStatus, WebhookDelivery, WebhookStatus};
use crate::domains::integrations::domain::{Kind, Run, Window};

impl From<records::AccountingEndpoint> for Endpoint {
    fn from(row: records::AccountingEndpoint) -> Self {
        Self {
            id: row.id,
            url: row.url,
            active: row.active,
            last_test_at: row.last_test_at,
            last_test_status: row.last_test_status,
        }
    }
}

impl From<records::AccountingDelivery> for Delivery {
    fn from(row: records::AccountingDelivery) -> Self {
        Self {
            id: row.id,
            event_name: row.event_name,
            idempotency_key: row.idempotency_key,
            subject: row.subject,
            body: row.body,
            correlation_id: row.correlation_id,
            status: row.status,
            attempts: u32::try_from(row.attempts).unwrap_or(0),
            resends: u32::try_from(row.resends).unwrap_or(0),
            next_attempt_at: row.next_attempt_at,
            last_attempt_at: row.last_attempt_at,
            last_status: row.last_status,
            last_error: row.last_error,
            accepted_at: row.accepted_at,
            failed_at: row.failed_at,
            created_at: row.created_at,
        }
    }
}

impl From<records::ReceiptReaderSetting> for ReaderSettings {
    fn from(row: records::ReceiptReaderSetting) -> Self {
        Self {
            enabled: row.enabled,
            provider: row.provider,
            url: row.url,
            has_secret: row.signing_secret.is_some(),
            sandbox: row.sandbox_outcome,
            declared_by_sub: row.declared_by_sub,
            declared_at: row.declared_at,
            declaration_version: row.declaration_version,
        }
    }
}

impl From<records::IntegrationSubscription> for Subscription {
    fn from(row: records::IntegrationSubscription) -> Self {
        Self {
            id: row.id,
            name: row.name,
            url: row.url,
            patterns: row.patterns.0,
            secret_reference: row.env_name.and_then(|name| SecretRef::Env(name).reference()),
            secret_kind: row.secret_kind,
            active: row.active,
            failures: u32::try_from(row.failures).unwrap_or(0),
            created_by_sub: row.created_by_sub,
            receives_after: u64::try_from(row.receives_after).unwrap_or(0),
            rotated_at: row.rotated_at,
            created_at: row.created_at,
        }
    }
}

impl From<records::WebhookDeliveryRow> for WebhookDelivery {
    fn from(row: records::WebhookDeliveryRow) -> Self {
        Self {
            id: row.id,
            subscription_id: row.subscription_id,
            event_id: row.event_id,
            event_name: row.event_name,
            body: row.body,
            correlation_id: row.correlation_id,
            status: WebhookStatus::parse(&row.status).unwrap_or(WebhookStatus::Failed),
            attempts: u32::try_from(row.attempts).unwrap_or(0),
            resends: u32::try_from(row.resends).unwrap_or(0),
            next_attempt_at: row.next_attempt_at,
            last_status: row.last_status,
            last_error: row.last_error,
            last_latency_ms: row.last_latency_ms,
            accepted_at: row.accepted_at,
            failed_at: row.failed_at,
            created_at: row.created_at,
        }
    }
}

impl From<records::InboxEventRow> for InboxEvent {
    fn from(row: records::InboxEventRow) -> Self {
        Self {
            id: row.id,
            consumer: row.consumer,
            provider: row.provider,
            event_id: row.event_id,
            payload: row.payload.into_inner(),
            status: InboxStatus::parse(&row.status).unwrap_or(InboxStatus::Dead),
            attempts: u32::try_from(row.attempts).unwrap_or(0),
            result: row.result,
            error: row.error,
            correlation_id: row.correlation_id,
            received_at: row.received_at,
            next_attempt_at: row.next_attempt_at,
            processed_at: row.processed_at,
            dead_at: row.dead_at,
        }
    }
}

fn count(value: i32) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

impl From<records::ReconciliationRunRow> for Run {
    fn from(row: records::ReconciliationRunRow) -> Self {
        Self {
            id: row.id,
            kind: Kind::parse(&row.kind).unwrap_or(Kind::Internal),
            subscription_id: row.subscription_id.and_then(|id| u64::try_from(id).ok()),
            window: Window {
                from: row.window_from,
                to: row.window_to,
            },
            operator_sub: row.operator_sub,
            published: count(row.published),
            received: row.received.map(count),
            matched: count(row.matched),
            missing: count(row.missing),
            unknown: count(row.unknown),
            duplicates: count(row.duplicates),
            orphans: count(row.orphans),
            recreated: count(row.recreated),
            missing_ids: row.missing_ids.0,
            unknown_ids: row.unknown_ids.0,
            redelivered: count(row.redelivered),
            redelivered_at: row.redelivered_at,
            redelivered_by: row.redelivered_by,
            created_at: row.created_at,
        }
    }
}

impl From<records::SupportIncidentRow> for Incident {
    fn from(row: records::SupportIncidentRow) -> Self {
        let reference = row
            .reference_kind
            .as_deref()
            .and_then(ReferenceKind::parse)
            .zip(row.reference)
            .map(|(kind, id)| Reference { kind, id });

        Self {
            id: row.id,
            kind: IncidentKind::parse(&row.kind).unwrap_or(IncidentKind::Manual),
            severity: Severity::parse(&row.severity).unwrap_or(Severity::S4),
            title: row.title,
            reference,
            status: IncidentStatus::parse(&row.status).unwrap_or(IncidentStatus::Open),
            opened_by_sub: row.opened_by_sub,
            opened_at: row.opened_at,
            responded_at: row.responded_at,
            responded_by_sub: row.responded_by_sub,
            mitigated_at: row.mitigated_at,
            mitigation: row.mitigation,
            resolved_at: row.resolved_at,
            resolved_by_sub: row.resolved_by_sub,
            resolution: row.resolution,
        }
    }
}
