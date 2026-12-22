//! The events of the outbox the relay gave up on.

use crate::domains::integrations::application::ports::{Answering, DeadLetters};
use crate::domains::integrations::domain::{DeadLetter, DeadLetterRefusal, Masked, Source, mask};
use crate::shared::auth::User;
use crate::shared::events::{self, Discard, OutboxEvent};
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct OutboxDeadLetters;

fn letter(event: &OutboxEvent) -> DeadLetter {
    DeadLetter {
        source: Source::Outbox,
        id: event.id,
        event: event.name.clone(),
        reference: event.event_id.clone(),
        target: None,
        attempts: u32::try_from(event.attempts).unwrap_or(0),
        error: event.last_error.clone(),
        failed_at: event.failed_at.unwrap_or(event.occurred_at),
    }
}

impl DeadLetters for OutboxDeadLetters {
    fn failed<'a>(&'a self, tenant: &'a Tenant, limit: u64) -> Answering<'a, Vec<DeadLetter>> {
        Box::pin(async move {
            let events = events::failed_events(TenantScope::of(tenant), limit).await?;

            Ok(events.iter().map(letter).collect())
        })
    }

    fn find<'a>(&'a self, tenant: &'a Tenant, id: u64) -> Answering<'a, Option<(DeadLetter, Masked)>> {
        Box::pin(async move {
            let found = events::failed_event(TenantScope::of(tenant), id).await?;

            Ok(found.map(|event| (letter(&event), mask(&event.name, &event.payload.0))))
        })
    }

    fn resend<'a>(
        &'a self,
        tenant: &'a Tenant,
        _actor: &'a User,
        id: u64,
    ) -> Answering<'a, Result<(), DeadLetterRefusal>> {
        Box::pin(async move {
            let done = events::retry_event(TenantScope::of(tenant), id).await?;

            Ok(done.then_some(()).ok_or(DeadLetterRefusal::NotFailed))
        })
    }

    fn discard<'a>(&'a self, tenant: &'a Tenant, id: u64, by: &'a Discard) -> Answering<'a, Option<DeadLetter>> {
        Box::pin(async move {
            let discarded = events::discard_event(TenantScope::of(tenant), id, by).await?;

            Ok(discarded.as_ref().map(letter))
        })
    }
}
