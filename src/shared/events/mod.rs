//! Events for the rest of the platform, kept in the tenant's outbox until a relay delivers them, and
//! the correlation id that ties them to the request behind them.

mod correlation;
pub mod idempotency;
mod outbox;
mod relay;
mod signature;

pub use correlation::{CORRELATION_HEADER, causation_id, correlate, correlation_id, resume_correlation};
pub use outbox::{OutboxEvent, publish};
pub use relay::{Delivered, Webhook, WebhookError, relay, retry_failed};
pub use signature::{hmac_hex, same_signature};

#[cfg(test)]
mod tests {
    mod relay_tests;
}
