//! What the integration pages are given.

use serde::Serialize;

use crate::domains::integrations::{Delivery, DeliveryStatus, Endpoint, ReaderSettings};

#[derive(Serialize)]
pub struct EndpointView {
    pub url: String,
    pub active: bool,
    /// That a secret is kept. It is never given back.
    pub has_secret: bool,
    pub last_test_at: Option<String>,
    pub last_test_status: Option<i32>,
}

impl From<Endpoint> for EndpointView {
    fn from(endpoint: Endpoint) -> Self {
        Self {
            url: endpoint.url,
            active: endpoint.active,
            has_secret: true,
            last_test_at: endpoint.last_test_at.map(|at| at.to_string()),
            last_test_status: endpoint.last_test_status,
        }
    }
}

#[derive(Serialize)]
pub struct DeliveryView {
    pub id: u64,
    pub event: String,
    pub key: String,
    pub subject: String,
    pub status: &'static str,
    pub attempts: u32,
    pub resends: u32,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub last_attempt_at: Option<String>,
    pub next_attempt_at: Option<String>,
    pub accepted_at: Option<String>,
    pub failed_at: Option<String>,
    pub created_at: String,
}

impl From<&Delivery> for DeliveryView {
    fn from(delivery: &Delivery) -> Self {
        let pending = delivery.status == DeliveryStatus::Pending;

        Self {
            id: delivery.id,
            event: delivery.event_name.clone(),
            key: delivery.idempotency_key.clone(),
            subject: delivery.subject.clone(),
            status: delivery.status.as_str(),
            attempts: delivery.attempts,
            resends: delivery.resends,
            last_status: delivery.last_status,
            last_error: delivery.last_error.clone(),
            last_attempt_at: delivery.last_attempt_at.map(|at| at.to_string()),
            next_attempt_at: delivery.next_attempt_at.filter(|_| pending).map(|at| at.to_string()),
            accepted_at: delivery.accepted_at.map(|at| at.to_string()),
            failed_at: delivery.failed_at.map(|at| at.to_string()),
            created_at: delivery.created_at.to_string(),
        }
    }
}

#[derive(Serialize)]
pub struct ReaderView {
    pub enabled: bool,
    pub provider: &'static str,
    pub url: Option<String>,
    /// That a secret is kept. It is never given back.
    pub has_secret: bool,
    pub sandbox: &'static str,
    pub declared_at: Option<String>,
    pub declaration_version: Option<String>,
}

impl From<ReaderSettings> for ReaderView {
    fn from(settings: ReaderSettings) -> Self {
        Self {
            enabled: settings.enabled,
            provider: settings.provider.as_str(),
            url: settings.url,
            has_secret: settings.has_secret,
            sandbox: settings.sandbox.as_str(),
            declared_at: settings.declared_at.map(|at| at.to_string()),
            declaration_version: settings.declaration_version,
        }
    }
}
