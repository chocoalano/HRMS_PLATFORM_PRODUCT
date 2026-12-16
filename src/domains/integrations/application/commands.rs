//! What a person asks of the integrations.

use crate::domains::integrations::domain::{ReaderProvider, SandboxReading};

/// The accounting endpoint as the page sends it. No secret keeps the one already saved.
#[derive(Clone)]
pub struct EndpointCommand {
    pub url: String,
    pub signing_secret: Option<String>,
    pub active: bool,
}

/// The form fields that carry the secret, which are never flashed back as old input.
pub const SECRET_FIELDS: [&str; 2] = ["signing_secret", "secret"];

/// An event to leave for the accounting system, which sends it with the body and key it has now.
#[derive(Clone, Debug)]
pub struct Draft {
    pub event_name: String,
    pub idempotency_key: String,
    pub subject: String,
    pub payload: serde_json::Value,
}

/// The receipt reader as the page sends it. No secret keeps the one already saved.
#[derive(Clone)]
pub struct ReaderCommand {
    pub enabled: bool,
    pub provider: ReaderProvider,
    pub url: Option<String>,
    pub secret: Option<String>,
    pub sandbox: SandboxReading,
    /// The person says the files may leave the application.
    pub declared: bool,
}
