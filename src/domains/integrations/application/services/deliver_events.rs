//! What leaves for the accounting system, and what happens when it does not arrive: a delivery is
//! made in the transaction of the change it tells of, sent by the scheduler, tried again after
//! 1, 5, 30, 120 and 720 minutes, set aside after the sixth failure, and sent again by a person.

use std::time::Instant;

use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use crate::domains::integrations::application::commands::Draft;
use crate::domains::integrations::application::ports::{Call, Journal, Outcomes, Ports, Receiver};
use crate::domains::integrations::domain::policies::{LEASE_MINUTES, signature, wait_after};
use crate::domains::integrations::domain::repositories::{DeliveryRepository, EndpointRepository};
use crate::domains::integrations::domain::{
    AuditAction, AuditEntry, Delivery, DeliveryStatus, IntegrationRefusal, Outcome, Outgoing,
};
use crate::shared::auth::User;
use crate::shared::events::correlation_id;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, IntegrationRefusal>>;

/// Deliveries taken up for one tenant in one run.
const BATCH: u64 = 50;
/// What the failed queue page lists.
const QUEUE: u64 = 200;

/// Leaves an event for the accounting system, when the tenant has an active endpoint. Call it in the
/// transaction of the change it tells of, so that neither is saved without the other; sending is
/// done later and never holds that transaction. The same key leaves one delivery however often it is
/// asked for. `true` when a delivery was made.
pub async fn enqueue(ports: &impl Ports, tenant: &Tenant, draft: &Draft) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    if !ports
        .endpoints()
        .endpoint(scope)
        .await?
        .is_some_and(|endpoint| endpoint.active)
    {
        return Ok(false);
    }
    let body = json!({
        "event_id": laravel::str::uuid().to_string(),
        "name": draft.event_name,
        "tenant_id": tenant.sso_tenant_id,
        "subject": draft.subject,
        "occurred_at": laravel::now().timestamp().to_string(),
        "correlation_id": correlation_id(),
        "payload": draft.payload,
    })
    .to_string();

    ports
        .deliveries()
        .add(
            scope,
            &Outgoing {
                event_name: draft.event_name.clone(),
                idempotency_key: draft.idempotency_key.clone(),
                subject: draft.subject.clone(),
                body,
                correlation_id: Some(correlation_id()),
            },
        )
        .await
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Delivered {
    pub accepted: u64,
    pub retrying: u64,
    pub failed: u64,
}

/// Sends what is due in the tenant, oldest first. Each delivery is taken by one run only, so that a
/// second run, or a second server, never sends the same try twice.
pub async fn deliver_due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Delivered> {
    let scope = TenantScope::of(tenant);
    let mut done = Delivered::default();
    let now = laravel::now().timestamp();

    for id in ports.deliveries().due(scope, now, BATCH).await? {
        // The tries before this one took their time: it is held and signed from when it is made.
        let now = laravel::now().timestamp();
        let until = now + LEASE_MINUTES.minutes();
        let Some(delivery) = ports.deliveries().claim(scope, id, now, until).await? else {
            continue;
        };
        let started = Instant::now();
        let outcome = match ports.endpoints().target(scope, true).await? {
            None => Outcome::NoEndpoint,
            Some(target) => {
                let timestamp = now.as_second().to_string();
                let signed = signature(&target.secret, &timestamp, delivery.body.as_bytes());
                ports
                    .receiver()
                    .send(
                        &target,
                        &Call {
                            event: &delivery.event_name,
                            key: &delivery.idempotency_key,
                            body: &delivery.body,
                            timestamp: &timestamp,
                            signature: &signed,
                            correlation_id: delivery.correlation_id.as_deref(),
                        },
                    )
                    .await
            }
        };
        // Nothing was waited for when nothing was called.
        let called = !matches!(outcome, Outcome::NoEndpoint | Outcome::Forbidden);
        let latency_ms = called
            .then(|| i32::try_from(started.elapsed().as_millis()).ok())
            .flatten();
        match settle(ports, tenant, &delivery, outcome, latency_ms, now).await? {
            DeliveryStatus::Accepted => done.accepted += 1,
            DeliveryStatus::Failed => done.failed += 1,
            DeliveryStatus::Pending | DeliveryStatus::Cancelled | DeliveryStatus::Discarded => done.retrying += 1,
        }
    }

    Ok(done)
}

/// Writes how a try ended, and tells whoever the delivery was for when it ended for good.
async fn settle(
    ports: &impl Ports,
    tenant: &Tenant,
    delivery: &Delivery,
    outcome: Outcome,
    latency_ms: Option<i32>,
    now: Timestamp,
) -> laravel::Result<DeliveryStatus> {
    let scope = TenantScope::of(tenant);
    let key = delivery.idempotency_key.as_str();

    laravel::db::transaction(async |_| {
        if let Outcome::Accepted(code) = outcome {
            // Written even over a delivery called off meanwhile: the receiver does have it.
            ports
                .deliveries()
                .accepted(scope, delivery.id, now, i32::from(code), latency_ms)
                .await?;
            ports.outcomes().accepted(tenant, key).await?;

            return Ok(DeliveryStatus::Accepted);
        }
        let error = outcome.describe();
        match wait_after(delivery.attempts) {
            Some(minutes) => {
                let waiting = ports
                    .deliveries()
                    .retry_at(
                        scope,
                        delivery.id,
                        now + minutes.minutes(),
                        outcome.status(),
                        latency_ms,
                        &error,
                    )
                    .await?;

                Ok(if waiting {
                    DeliveryStatus::Pending
                } else {
                    DeliveryStatus::Cancelled
                })
            }
            None => {
                let given_up = ports
                    .deliveries()
                    .give_up(scope, delivery.id, now, outcome.status(), latency_ms, &error)
                    .await?;
                // Called off while it was out: there is nothing to tell of and nothing to send again.
                if !given_up {
                    return Ok(DeliveryStatus::Cancelled);
                }
                ports.outcomes().gave_up(tenant, key).await?;
                let entry = AuditEntry {
                    action: AuditAction::DeliveryFailed,
                    subject: format!("integrations:delivery:{}", delivery.id),
                    meta: json!({
                        "idempotency_key": key,
                        "event": delivery.event_name,
                        "attempts": delivery.attempts,
                        "status": outcome.status(),
                    }),
                };
                ports.journal().audit(tenant, None, entry).await?;

                Ok(DeliveryStatus::Failed)
            }
        }
    })
    .await
}

/// Sends a delivery from the failed queue again, with the body and the key it had. It is due at
/// once, with its tries counted anew.
pub async fn resend(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(delivery) = ports.deliveries().delivery(scope, id).await? else {
            return Ok(Err(IntegrationRefusal::UnknownDelivery));
        };
        if delivery.status != DeliveryStatus::Failed
            || !ports
                .deliveries()
                .requeue(scope, id, laravel::now().timestamp())
                .await?
        {
            return Ok(Err(IntegrationRefusal::NotFailed));
        }
        let entry = AuditEntry {
            action: AuditAction::DeliveryResent,
            subject: format!("integrations:delivery:{id}"),
            meta: json!({
                "idempotency_key": delivery.idempotency_key,
                "event": delivery.event_name,
                "resends": delivery.resends + 1,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Calls off what has not arrived under a key, because what it carries was replaced.
pub async fn cancel(ports: &impl Ports, scope: TenantScope, key: &str) -> laravel::Result<bool> {
    ports.deliveries().cancel(scope, key).await
}

/// The delivery made under a key, if one was.
pub async fn delivery_of(ports: &impl Ports, scope: TenantScope, key: &str) -> laravel::Result<Option<Delivery>> {
    ports.deliveries().by_key(scope, key).await
}

#[derive(Debug)]
pub struct Queue {
    pub deliveries: Vec<Delivery>,
    pub pending: u64,
    pub failed: u64,
    pub accepted: u64,
}

pub async fn queue(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Queue> {
    Ok(Queue {
        deliveries: ports.deliveries().recent(scope, QUEUE).await?,
        pending: ports.deliveries().count(scope, DeliveryStatus::Pending).await?,
        failed: ports.deliveries().count(scope, DeliveryStatus::Failed).await?,
        accepted: ports.deliveries().count(scope, DeliveryStatus::Accepted).await?,
    })
}
