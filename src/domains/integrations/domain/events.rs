//! What is kept about a change. Nothing secret, and no full address: it may hold a token.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    EndpointSaved,
    EndpointTested,
    DeliveryFailed,
    DeliveryResent,
    ReaderSaved,
    ReceiptSent,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EndpointSaved => "integrations.endpoint_saved",
            Self::EndpointTested => "integrations.endpoint_tested",
            Self::DeliveryFailed => "integrations.delivery_failed",
            Self::DeliveryResent => "integrations.delivery_resent",
            Self::ReaderSaved => "integrations.reader_saved",
            Self::ReceiptSent => "integrations.receipt_sent",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
