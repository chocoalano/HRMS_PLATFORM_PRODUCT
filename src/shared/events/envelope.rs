//! What an event looks like to whoever receives it: the envelope, spec version 1. The body the relay
//! sends is `Envelope::to_json`; the fields a receiver already reads keep their names and values,
//! and what is new is only added.

use serde_json::{Value, json};

use super::OutboxEvent;

pub const SPEC_VERSION: &str = "1";

/// The number a name ends in (`hrms.timeoff.approved.v1` is version 1). A name without one, with a
/// zero or a leading zero, or outside `hrms.`, has no version, and is not an event.
pub fn version_of(name: &str) -> Option<u32> {
    let (stem, digits) = name.rsplit_once(".v")?;
    let named = stem
        .strip_prefix("hrms.")
        .is_some_and(|rest| rest.split('.').all(|part| !part.is_empty()));
    let counted = !digits.starts_with('0') && digits.bytes().all(|byte| byte.is_ascii_digit());

    if named && counted { digits.parse().ok() } else { None }
}

/// Where the catalog describes the event.
pub fn schema_of(name: &str) -> String {
    format!("urn:hrms:event:{name}")
}

/// An event of the outbox, as the envelope says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    pub event_id: String,
    pub name: String,
    pub version: u32,
    pub tenant_id: String,
    pub occurred_at: String,
    pub correlation_id: Option<String>,
    pub causation_id: Option<String>,
    pub actor_sub: Option<String>,
    pub subject: String,
    pub payload: Value,
}

impl Envelope {
    /// A row written before the version had a column reads it from its name.
    pub fn of(event: &OutboxEvent) -> Self {
        let stored = event.event_version.and_then(|version| u32::try_from(version).ok());

        Self {
            event_id: event.event_id.clone(),
            name: event.name.clone(),
            version: version_of(&event.name).or(stored).unwrap_or(1),
            tenant_id: event.tenant_public_id.clone(),
            occurred_at: event.occurred_at.to_string(),
            correlation_id: event.correlation_id.clone(),
            causation_id: event.causation_id.clone(),
            actor_sub: event.actor_sub.clone(),
            subject: event.subject.clone(),
            payload: event.payload.0.clone(),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "spec_version": SPEC_VERSION,
            "event_id": self.event_id,
            "name": self.name,
            "version": self.version,
            "tenant_id": self.tenant_id,
            "occurred_at": self.occurred_at,
            "correlation_id": self.correlation_id,
            "causation_id": self.causation_id,
            "actor_sub": self.actor_sub,
            "subject": self.subject,
            "payload": self.payload,
            "schema": schema_of(&self.name),
        })
    }
}
