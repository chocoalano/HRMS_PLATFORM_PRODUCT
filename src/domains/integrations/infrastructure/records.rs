//! The rows of the integration tables. Only the repositories read and write them.

use laravel::crypt::Encrypted;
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
