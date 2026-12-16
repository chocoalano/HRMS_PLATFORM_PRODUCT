//! The accounting system over HTTP, through the signed transport every outgoing call shares.

use crate::domains::integrations::application::ports::{Call, Receiver};
use crate::domains::integrations::domain::{Outcome, Silence, Target};
use crate::domains::integrations::infrastructure::signed_http::SignedHttp;

pub struct HttpReceiver {
    /// In production, an address inside the platform's network is refused.
    pub strict: bool,
}

impl Receiver for HttpReceiver {
    async fn send(&self, target: &Target, call: &Call<'_>) -> Outcome {
        let sent = SignedHttp { strict: self.strict }.deliver(&target.url, call).await;
        match sent {
            Ok(answer) if answer.successful() => Outcome::Accepted(answer.status),
            Ok(answer) => Outcome::Rejected(answer.status),
            Err(Silence::TimedOut) => Outcome::TimedOut,
            Err(Silence::Forbidden) => Outcome::Forbidden,
            Err(Silence::Unreachable) => Outcome::Unreachable,
        }
    }
}
