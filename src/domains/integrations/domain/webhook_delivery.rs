//! One event on its way to one subscription.

use laravel::time::{Timestamp, ToSpan};

use super::patterns::matches;
use super::subscription::Subscription;
use crate::shared::events::{Envelope, OutboxEvent};

/// How long a replaced secret still signs beside the new one.
pub const PREVIOUS_SECRET_HOURS: i64 = 24;
/// Deliveries taken up for one subscription in one run.
pub const PER_SUBSCRIPTION: u64 = 20;
pub const PREVIOUS_SIGNATURE_HEADER: &str = "x-hrms-signature-previous";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebhookStatus {
    /// Waiting for its first try, or for the next one.
    Pending,
    /// The receiver answered 2xx.
    Accepted,
    /// Tried as often as it may be.
    Failed,
    /// Set aside by a person, with a reason.
    Discarded,
}

impl WebhookStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Failed => "failed",
            Self::Discarded => "discarded",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Pending, Self::Accepted, Self::Failed, Self::Discarded]
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

/// The envelope of one event, fixed, for one subscription.
#[derive(Clone, Debug)]
pub struct NewWebhook {
    pub subscription_id: u64,
    pub event_id: String,
    pub event_name: String,
    pub body: String,
    pub correlation_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct WebhookDelivery {
    pub id: u64,
    pub subscription_id: u64,
    pub event_id: String,
    pub event_name: String,
    pub body: String,
    pub correlation_id: Option<String>,
    pub status: WebhookStatus,
    /// Tries since it was made, or since it was sent again.
    pub attempts: u32,
    pub resends: u32,
    pub next_attempt_at: Option<Timestamp>,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub last_latency_ms: Option<i32>,
    pub accepted_at: Option<Timestamp>,
    pub failed_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

/// How one try ended, as it is written down.
#[derive(Clone, Debug)]
pub struct Tried {
    pub status: Option<i32>,
    pub latency_ms: Option<i32>,
}

pub fn previous_still_signs(rotated_at: Timestamp, now: Timestamp) -> bool {
    now < rotated_at + PREVIOUS_SECRET_HOURS.hours()
}

/// What a subscription's delivery of an event is, without its body.
#[derive(Clone, Debug)]
pub struct Held {
    pub id: u64,
    pub event_id: String,
    pub status: WebhookStatus,
}

/// Whether the subscription is owed the event: it asks for it, and the event happened after the
/// subscription was switched on.
pub fn owed(subscription: &Subscription, event: &OutboxEvent) -> bool {
    event.id > subscription.receives_after
        && subscription
            .patterns
            .iter()
            .any(|pattern| matches(pattern, &event.name))
}

/// What the subscription is to be sent of the event: `None` when it is not owed it.
pub fn made_for(subscription: &Subscription, event: &OutboxEvent) -> Option<NewWebhook> {
    owed(subscription, event).then(|| NewWebhook {
        subscription_id: subscription.id,
        event_id: event.event_id.clone(),
        event_name: event.name.clone(),
        body: Envelope::of(event).to_json().to_string(),
        correlation_id: event.correlation_id.clone(),
    })
}
