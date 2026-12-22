//! A subscriber over HTTP, through the signed transport every outgoing call shares.

use crate::domains::integrations::application::ports::{Call, Sender};
use crate::domains::integrations::domain::{Outcome, Silence};
use crate::domains::integrations::infrastructure::signed_http::SignedHttp;

pub struct WebhookSender {
    /// In production, an address inside the platform's network is refused.
    pub strict: bool,
}

impl Sender for WebhookSender {
    async fn send(&self, url: &str, call: &Call<'_>, previous: Option<&str>) -> Outcome {
        let sent = SignedHttp { strict: self.strict }
            .deliver_rotating(url, call, previous)
            .await;
        match sent {
            Ok(answer) if answer.successful() => Outcome::Accepted(answer.status),
            Ok(answer) => Outcome::Rejected(answer.status),
            Err(Silence::TimedOut) => Outcome::TimedOut,
            Err(Silence::Forbidden) => Outcome::Forbidden,
            Err(Silence::Unreachable) => Outcome::Unreachable,
        }
    }
}
