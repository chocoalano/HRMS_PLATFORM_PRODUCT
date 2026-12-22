//! Hands each stored event to its consumer, once at a time, and tries again what failed.

use laravel::time::ToSpan;
use serde_json::json;

use crate::domains::integrations::application::ports::{Consumers, InboxPorts, Journal};
use crate::domains::integrations::domain::repositories::InboxRepository;
use crate::domains::integrations::domain::{
    AuditAction, AuditEntry, Consumed, INBOX_BATCH, INBOX_LEASE_MINUTES, INBOX_TRIES, InboxEvent, InboxStatus,
    retry_after, scrubbed,
};
use crate::shared::events::resume_correlation;
use crate::shared::tenancy::{Tenant, TenantScope};

// What is written beside an event that was not processed: never the consumer's own words, which may
// repeat what the sender wrote.
const NO_CONSUMER: &str = "Konsumen tidak terdaftar.";
const NOT_KNOWN: &str = "Konsumen tidak mengenal isinya.";
const BROKEN: &str = "Galat saat memproses; rinciannya ada di log.";
const ABANDONED: &str = "Percobaan terakhir tidak pernah selesai.";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Processed {
    pub processed: u64,
    pub retrying: u64,
    pub dead: u64,
}

/// Claims one event and hands it over. `None` when it is not due or somebody else has it. Call it
/// inside `tenancy::run` for the tenant.
pub async fn process(ports: &impl InboxPorts, tenant: &Tenant, id: u64) -> laravel::Result<Option<InboxStatus>> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let until = now + INBOX_LEASE_MINUTES.minutes();
    let Some(event) = ports.inbox().claim(scope, id, now, until).await? else {
        return Ok(None);
    };
    if event.attempts > INBOX_TRIES {
        return bury(ports, tenant, &event, ABANDONED).await.map(Some);
    }
    let consumers = ports.consumers().all().await?;
    let Some(consumer) = consumers.iter().find(|consumer| consumer.name() == event.consumer) else {
        return failed(ports, tenant, &event, NO_CONSUMER).await.map(Some);
    };
    // What the consumer writes down belongs to the request the report came in by.
    if let Some(id) = &event.correlation_id {
        resume_correlation(id);
    }

    match consumer.consume(tenant, &event.event_id, &event.payload).await {
        Ok(Consumed::Unknown) => failed(ports, tenant, &event, NOT_KNOWN).await.map(Some),
        Ok(consumed) => {
            let now = laravel::now().timestamp();
            ports
                .inbox()
                .processed(scope, id, event.attempts, consumed.as_str(), now)
                .await?;

            Ok(Some(InboxStatus::Processed))
        }
        Err(error) => {
            tracing::warn!(
                inbox_event = id,
                consumer = %event.consumer,
                "inbox event not processed: {}",
                scrubbed(&error.to_string(), &event.payload)
            );

            failed(ports, tenant, &event, BROKEN).await.map(Some)
        }
    }
}

/// Every event of the tenant that is due.
pub async fn process_due(ports: &impl InboxPorts, tenant: &Tenant) -> laravel::Result<Processed> {
    let now = laravel::now().timestamp();
    let due = ports.inbox().due(TenantScope::of(tenant), now, INBOX_BATCH).await?;
    let mut done = Processed::default();
    for id in due {
        match process(ports, tenant, id).await {
            Ok(Some(InboxStatus::Processed)) => done.processed += 1,
            Ok(Some(InboxStatus::Dead)) => done.dead += 1,
            Ok(Some(_)) => done.retrying += 1,
            Ok(None) => {}
            // One that cannot even be written down must not hold back those behind it.
            Err(error) => {
                tracing::warn!(inbox_event = id, "inbox event left as it was: {error}");
                done.retrying += 1;
            }
        }
    }

    Ok(done)
}

/// Writes down a try that did not work: another one later, or none.
async fn failed(
    ports: &impl InboxPorts,
    tenant: &Tenant,
    event: &InboxEvent,
    why: &str,
) -> laravel::Result<InboxStatus> {
    let Some(minutes) = retry_after(event.attempts) else {
        return bury(ports, tenant, event, why).await;
    };
    let at = laravel::now().timestamp() + minutes.minutes();
    ports
        .inbox()
        .retry_at(TenantScope::of(tenant), event.id, event.attempts, at, why)
        .await?;

    Ok(InboxStatus::Failed)
}

async fn bury(ports: &impl InboxPorts, tenant: &Tenant, event: &InboxEvent, why: &str) -> laravel::Result<InboxStatus> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();

    laravel::db::transaction(async |_| {
        if ports.inbox().dead(scope, event.id, event.attempts, now, why).await? {
            let entry = AuditEntry {
                action: AuditAction::InboxDead,
                subject: format!("inbox_event:{}", event.id),
                meta: json!({
                    "attempts": event.attempts,
                    "consumer": event.consumer,
                    "event_id": event.event_id,
                }),
            };
            ports.journal().audit(tenant, None, entry).await?;
        }

        Ok(InboxStatus::Dead)
    })
    .await
}
