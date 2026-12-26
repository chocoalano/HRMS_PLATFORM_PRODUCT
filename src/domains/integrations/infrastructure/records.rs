//! The rows of the integration tables. Only the repositories read and write them.

use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;

use crate::domains::integrations::domain::{DeliveryStatus, ReaderProvider, SandboxReading};

#[model(table = "accounting_endpoints")]
pub struct AccountingEndpoint {
    pub id: u64,
    pub tenant_id: u64,
    pub url: String,
    /// Sealed with the application's key; nothing serialises it.
    #[serde(skip)]
    pub signing_secret: Encrypted<String>,
    pub active: bool,
    pub last_test_at: Option<Timestamp>,
    pub last_test_status: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "accounting_deliveries")]
pub struct AccountingDelivery {
    pub id: u64,
    pub tenant_id: u64,
    pub event_name: String,
    pub idempotency_key: String,
    pub subject: String,
    pub body: String,
    pub correlation_id: Option<String>,
    pub status: DeliveryStatus,
    pub attempts: i32,
    pub resends: i32,
    pub next_attempt_at: Option<Timestamp>,
    pub last_attempt_at: Option<Timestamp>,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub last_latency_ms: Option<i32>,
    pub accepted_at: Option<Timestamp>,
    pub failed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "receipt_reader_settings")]
pub struct ReceiptReaderSetting {
    pub id: u64,
    pub tenant_id: u64,
    pub enabled: bool,
    pub provider: ReaderProvider,
    pub url: Option<String>,
    /// Sealed with the application's key; nothing serialises it.
    #[serde(skip)]
    pub signing_secret: Option<Encrypted<String>>,
    pub sandbox_outcome: SandboxReading,
    pub declared_by_sub: Option<String>,
    pub declared_at: Option<Timestamp>,
    pub declaration_version: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "integration_subscriptions")]
pub struct IntegrationSubscription {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub url: String,
    pub patterns: Json<Vec<String>>,
    pub secret_kind: String,
    /// Sealed with the application's key; nothing serialises it.
    #[serde(skip)]
    pub sealed_secret: Option<Encrypted<String>>,
    pub env_name: Option<String>,
    pub previous_kind: Option<String>,
    #[serde(skip)]
    pub previous_secret: Option<Encrypted<String>>,
    pub previous_env_name: Option<String>,
    pub rotated_at: Option<Timestamp>,
    pub active: bool,
    pub failures: i32,
    pub receives_after: i64,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "webhook_deliveries")]
pub struct WebhookDeliveryRow {
    pub id: u64,
    pub tenant_id: u64,
    pub subscription_id: u64,
    pub event_id: String,
    pub event_name: String,
    pub body: String,
    pub correlation_id: Option<String>,
    pub status: String,
    pub attempts: i32,
    pub resends: i32,
    pub next_attempt_at: Option<Timestamp>,
    pub last_attempt_at: Option<Timestamp>,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub last_latency_ms: Option<i32>,
    pub accepted_at: Option<Timestamp>,
    pub failed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "inbox_events")]
pub struct InboxEventRow {
    pub id: u64,
    pub tenant_id: u64,
    pub consumer: String,
    pub provider: String,
    pub event_id: String,
    pub status: String,
    pub attempts: i32,
    /// Sealed with the application's key; nothing serialises it.
    #[serde(skip)]
    pub payload: Encrypted<String>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub correlation_id: Option<String>,
    pub received_at: Timestamp,
    pub next_attempt_at: Option<Timestamp>,
    pub last_attempt_at: Option<Timestamp>,
    pub processed_at: Option<Timestamp>,
    pub dead_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "reconciliation_runs")]
pub struct ReconciliationRunRow {
    pub id: u64,
    pub tenant_id: u64,
    pub kind: String,
    pub subscription_id: Option<i64>,
    pub window_from: Timestamp,
    pub window_to: Timestamp,
    pub operator_sub: String,
    pub published: i32,
    pub received: Option<i32>,
    pub matched: i32,
    pub missing: i32,
    pub unknown: i32,
    pub duplicates: i32,
    pub orphans: i32,
    pub recreated: i32,
    pub missing_ids: Json<Vec<String>>,
    pub unknown_ids: Json<Vec<String>>,
    pub redelivered: i32,
    pub redelivered_at: Option<Timestamp>,
    pub redelivered_by: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "support_incidents")]
pub struct SupportIncidentRow {
    pub id: u64,
    pub tenant_id: u64,
    pub kind: String,
    pub severity: String,
    pub title: String,
    pub reference_kind: Option<String>,
    pub reference: Option<String>,
    pub status: String,
    pub opened_by_sub: Option<String>,
    pub auto_key: Option<String>,
    pub opened_at: Timestamp,
    pub responded_at: Option<Timestamp>,
    pub responded_by_sub: Option<String>,
    pub mitigated_at: Option<Timestamp>,
    pub mitigated_by_sub: Option<String>,
    pub mitigation: Option<String>,
    pub resolved_at: Option<Timestamp>,
    pub resolved_by_sub: Option<String>,
    pub resolution: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "support_sla_targets")]
pub struct SupportSlaTargetRow {
    pub id: u64,
    pub tenant_id: u64,
    pub severity: String,
    pub respond_minutes: Option<i32>,
    pub restore_minutes: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
