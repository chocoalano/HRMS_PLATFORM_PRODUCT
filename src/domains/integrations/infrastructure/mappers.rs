//! Rows to what the domain works with.

use super::records;
use crate::domains::integrations::domain::{Delivery, Endpoint, ReaderSettings};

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
