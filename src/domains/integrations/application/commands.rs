//! What a person asks of the integrations.

use crate::domains::integrations::domain::incident::{Reference, Severity};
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

/// A new subscription as it is asked for. It cannot be printed: it holds the secret.
#[derive(Clone)]
pub struct SubscriptionDraft {
    pub name: String,
    pub url: String,
    pub patterns: Vec<String>,
    /// The person says that everything may leave, which `*` needs.
    pub everything: bool,
    /// The secret itself, or `env:HRMS_INTEGRATION_<NAME>`.
    pub secret: String,
}

/// What may be changed of a subscription. The secret is rotated on its own.
#[derive(Clone, Debug)]
pub struct SubscriptionChange {
    pub name: String,
    pub url: String,
    pub patterns: Vec<String>,
    pub everything: bool,
}

/// A report as it arrived, nothing of it believed yet.
pub struct Incoming<'a> {
    pub provider: &'a str,
    pub event_id: &'a str,
    pub timestamp: &'a str,
    pub signature: &'a str,
    pub content: &'a [u8],
}

/// An incident as a person opens it.
#[derive(Clone, Debug)]
pub struct IncidentDraft {
    pub severity: Severity,
    pub title: String,
    pub reference: Option<Reference>,
}
