//! A report another system posts: judged, stored once, and left for the job. Nothing is stored of
//! one that is refused.

use crate::domains::integrations::application::commands::Incoming;
use crate::domains::integrations::application::jobs::ProcessInboxJob;
use crate::domains::integrations::application::ports::{Consumers, Directory, InboxPorts};
use crate::domains::integrations::domain::repositories::InboxRepository;
use crate::domains::integrations::domain::{EVENT_ID_MAX, NewInbox, authentic};
use crate::shared::events::correlation_id;
use crate::shared::tenancy::{self, TenantScope};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    Accepted,
    /// The consumer has this event id already.
    Duplicate,
    /// No such sender, or no such tenant.
    Unknown,
    /// Not signed by the sender, or too old or too new.
    Forged,
    /// Signed, but not something the consumer takes.
    Unreadable,
}

pub async fn receive(ports: &impl InboxPorts, incoming: Incoming<'_>) -> laravel::Result<Received> {
    let now = laravel::now().timestamp();
    let consumers = ports.consumers().all().await?;
    let Some(consumer) = consumers
        .iter()
        .find(|consumer| consumer.provider() == incoming.provider)
    else {
        return Ok(Received::Unknown);
    };
    let secret = consumer.secret();
    if secret.is_empty() {
        return Ok(Received::Unknown);
    }
    if !authentic(
        &secret,
        incoming.timestamp,
        incoming.event_id,
        incoming.content,
        incoming.signature,
        now,
    ) {
        return Ok(Received::Forged);
    }

    let addressee = consumer.addressee(incoming.content);
    let named = !incoming.event_id.is_empty() && incoming.event_id.chars().count() <= EVENT_ID_MAX;
    let (Some(public_id), true, Ok(payload)) = (addressee, named, std::str::from_utf8(incoming.content)) else {
        return Ok(Received::Unreadable);
    };
    // Named by the signed body, never by anything the signature does not cover.
    let Some(tenant) = ports.directory().tenant(&public_id).await? else {
        return Ok(Received::Unknown);
    };
    let new = NewInbox {
        consumer: consumer.name().to_owned(),
        provider: consumer.provider().to_owned(),
        event_id: incoming.event_id.to_owned(),
        payload: payload.to_owned(),
        correlation_id: correlation_id(),
    };
    let stored = tenancy::run(&tenant, async || {
        ports.inbox().add(TenantScope::of(&tenant), &new, now).await
    })
    .await?;
    let Some(id) = stored else {
        return Ok(Received::Duplicate);
    };

    // The event is kept by now: a queue that will not take it leaves it to the scheduled run.
    if let Err(error) = ProcessInboxJob::new(&tenant, id, &new.correlation_id).dispatch().await {
        laravel::report(error);
    }

    Ok(Received::Accepted)
}
