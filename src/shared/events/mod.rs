//! Events for the rest of the platform, kept in the tenant's outbox until a relay delivers them, and
//! the correlation id that ties them to the request behind them.

pub mod catalog;
mod correlation;
mod dead_letters;
pub mod envelope;
mod fanout;
pub mod idempotency;
mod outbox;
mod relay;
mod signature;

pub use correlation::{CORRELATION_HEADER, causation_id, correlate, correlation_id, resume_correlation};
pub use dead_letters::{
    DeadLetterAction, Discard, OUTBOX, discard_event, discarded_ids, failed_event, failed_events, record_discard,
    retry_event,
};
pub use envelope::{Envelope, SPEC_VERSION, version_of};
pub use fanout::{Fanned, Fanout};
pub use outbox::{
    OutboxEvent, QueueState, by_correlation, events_by_ids, latest_id, publish, published_between, queue_state,
    webhook_configured,
};
pub use relay::{Delivered, Webhook, WebhookError, relay, retry_failed};
pub use signature::{hmac_hex, same_signature};

#[cfg(test)]
mod tests {
    mod catalog_tests;
    mod envelope_tests;
    mod relay_tests;
}
