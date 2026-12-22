//! What the signature provider reports, as the inbox hands it on: the consumer named `esign`.

use serde_json::Value;

use crate::domains::employees::application::ports::SignatureProvider as _;
use crate::domains::employees::application::services::manage_signatures::{self, Report};
use crate::domains::employees::domain::{Applied, SignatureReport};
use crate::domains::employees::infrastructure::simulated_signatures::{ESignWebhook, SimulatedSignatures};
use crate::domains::employees::ports;
use crate::domains::integrations::{Answering, Consumed, InboundConsumer};
use crate::shared::tenancy::Tenant;

/// Characters kept of why a letter was refused.
const REASON_KEPT: usize = 500;

fn read(content: &[u8]) -> Value {
    serde_json::from_slice(content).unwrap_or_default()
}

fn text<'a>(body: &'a Value, name: &str) -> &'a str {
    body[name].as_str().unwrap_or_default()
}

pub struct ESignConsumer;

impl InboundConsumer for ESignConsumer {
    fn name(&self) -> &'static str {
        "esign"
    }

    fn provider(&self) -> &'static str {
        SimulatedSignatures.name()
    }

    fn secret(&self) -> String {
        laravel::config().section::<ESignWebhook>().secret.clone()
    }

    fn addressee(&self, content: &[u8]) -> Option<String> {
        let body = read(content);

        SignatureReport::parse(text(&body, "event")).map(|_| text(&body, "tenant").to_owned())
    }

    fn consume<'a>(&'a self, tenant: &'a Tenant, event_id: &'a str, content: &'a str) -> Answering<'a, Consumed> {
        Box::pin(async move {
            let body = read(content.as_bytes());
            let Some(report) = SignatureReport::parse(text(&body, "event")) else {
                return Ok(Consumed::Ignored);
            };
            let report = Report {
                event_id: event_id.to_owned(),
                report,
                reason: body["reason"]
                    .as_str()
                    .map(|reason| reason.chars().take(REASON_KEPT).collect()),
            };
            let applied = manage_signatures::reported(&ports(), tenant, text(&body, "reference"), report).await?;

            Ok(match applied {
                Some(Applied::Done) => Consumed::Applied,
                Some(Applied::Duplicate) => Consumed::Duplicate,
                Some(Applied::Ignored) => Consumed::Ignored,
                None => Consumed::Unknown,
            })
        })
    }
}
