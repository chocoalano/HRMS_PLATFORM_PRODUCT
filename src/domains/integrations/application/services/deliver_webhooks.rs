//! An event of the outbox becomes one delivery for each subscription that asks for it, and each
//! delivery is sent on its own: one receiver that is down holds back nobody else's.

use std::time::Instant;

use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use crate::domains::integrations::application::ports::{
    Bell, Call, Journal, Operators, Sender, Variables, WebhookPorts,
};
use crate::domains::integrations::application::services::deliver_events::Delivered;
use crate::domains::integrations::application::services::manage_subscriptions::stale_key;
use crate::domains::integrations::domain::policies::{LEASE_MINUTES, check_url, signature, wait_after};
use crate::domains::integrations::domain::repositories::{SubscriptionRepository, WebhookRepository};
use crate::domains::integrations::domain::secret_ref::{SecretRefusal, tenant_prefix};
use crate::domains::integrations::domain::subscription::Subscription;
use crate::domains::integrations::domain::{
    AuditAction, AuditEntry, Outcome, PER_SUBSCRIPTION, SubscriptionRefusal, Tried, WebhookDelivery, WebhookStatus,
    made_for, previous_still_signs,
};
use crate::shared::auth::User;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, SubscriptionRefusal>>;

/// What a page lists of one subscription.
const HISTORY: u64 = 200;
const NO_SECRET: &str = "Rahasia penandatangan tidak tersedia atau terlalu pendek";
/// The reference names a variable that is not under the tenant's prefix: written before there was one, or
/// meant for another tenant. It says nothing of which variable.
const STALE_REFERENCE: &str = "Rujukan rahasia tidak sesuai awalan variabel organisasi ini";

/// Outbox rows up to the answer interest nobody; `None` when nobody is subscribed at all.
pub async fn wanted_after(ports: &impl WebhookPorts, scope: TenantScope) -> laravel::Result<Option<u64>> {
    let active = ports.subscriptions().active(scope).await?;

    Ok(active.iter().map(|subscription| subscription.receives_after).min())
}

/// Leaves a delivery for every subscription that asks for the event. Call it in the transaction that
/// records that the event was passed on. How many were made.
pub async fn fan_out(ports: &impl WebhookPorts, tenant: &Tenant, event: &OutboxEvent) -> laravel::Result<u64> {
    let scope = TenantScope::of(tenant);
    let mut made = 0;
    for subscription in ports.subscriptions().active(scope).await? {
        let Some(new) = made_for(&subscription, event) else {
            continue;
        };
        if ports.webhooks().add(scope, &new).await? {
            made += 1;
        }
    }

    Ok(made)
}

/// Sends what is due, one subscription after another, so that each has its own share of a run. A
/// receiver that does not answer is left after one try until the next run.
pub async fn deliver_due(ports: &impl WebhookPorts, tenant: &Tenant) -> laravel::Result<Delivered> {
    let scope = TenantScope::of(tenant);
    let mut done = Delivered::default();

    for subscription in ports.subscriptions().active(scope).await? {
        let due = ports
            .webhooks()
            .due(scope, subscription.id, laravel::now().timestamp(), PER_SUBSCRIPTION)
            .await?;
        for id in due {
            // Switched off or changed while the ones before were on their way.
            let current = ports.subscriptions().find(scope, subscription.id).await?;
            let Some(current) = current.filter(|current| current.active) else {
                break;
            };
            let now = laravel::now().timestamp();
            let until = now + LEASE_MINUTES.minutes();
            let Some(delivery) = ports.webhooks().claim(scope, id, now, until).await? else {
                continue;
            };
            let attempt = attempt(ports, tenant, scope, &current, &delivery, now).await?;
            match settle(ports, tenant, &delivery, &attempt, now).await? {
                WebhookStatus::Accepted => done.accepted += 1,
                WebhookStatus::Failed => done.failed += 1,
                WebhookStatus::Pending | WebhookStatus::Discarded => done.retrying += 1,
            }
            if attempt.unanswered {
                break;
            }
        }
    }

    Ok(done)
}

/// How one try went.
struct Attempt {
    accepted: bool,
    /// Nothing answered, or nothing could be sent: the next one would fare the same.
    unanswered: bool,
    tried: Tried,
    error: String,
}

async fn attempt(
    ports: &impl WebhookPorts,
    tenant: &Tenant,
    scope: TenantScope,
    subscription: &Subscription,
    delivery: &WebhookDelivery,
    now: Timestamp,
) -> laravel::Result<Attempt> {
    let prefix = tenant_prefix(&tenant.sso_tenant_id);
    let variable = |name: &str| ports.variables().variable(name);
    let signing = ports.subscriptions().signing(scope, subscription.id).await?;
    let resolved = signing
        .as_ref()
        .map(|signing| signing.current.resolve(&prefix, variable));
    let (Some(signing), Some(Ok(secret))) = (signing, resolved.clone()) else {
        let stale = matches!(resolved, Some(Err(SecretRefusal::EnvName)));
        if stale {
            let title = format!(
                "Rahasia langganan {} perlu diganti: variabelnya tidak berawalan milik organisasi ini.",
                subscription.name
            );
            if let Err(error) = ports
                .bell()
                .tell_managers(tenant, &stale_key(subscription.id), &title)
                .await
            {
                laravel::report(error);
            }
        }

        return Ok(Attempt {
            accepted: false,
            unanswered: true,
            tried: Tried {
                status: None,
                latency_ms: None,
            },
            error: if stale { STALE_REFERENCE } else { NO_SECRET }.to_owned(),
        });
    };

    // Judged again: what was saved where nothing is strict is not called where it is.
    let (outcome, latency_ms) = if check_url(&subscription.url, ports.strict()).is_err() {
        (Outcome::Forbidden, None)
    } else {
        let timestamp = now.as_second().to_string();
        let signed = signature(&secret, &timestamp, delivery.body.as_bytes());
        let previous = signing
            .rotated_at
            .filter(|rotated| previous_still_signs(*rotated, now))
            .and(signing.previous.as_ref())
            .and_then(|previous| previous.resolve(&prefix, variable).ok())
            .map(|previous| signature(&previous, &timestamp, delivery.body.as_bytes()));
        let call = Call {
            event: &delivery.event_name,
            key: &delivery.event_id,
            body: &delivery.body,
            timestamp: &timestamp,
            signature: &signed,
            correlation_id: delivery.correlation_id.as_deref(),
        };
        let started = Instant::now();
        let outcome = ports.sender().send(&subscription.url, &call, previous.as_deref()).await;

        (outcome, i32::try_from(started.elapsed().as_millis()).ok())
    };

    Ok(Attempt {
        accepted: outcome.is_accepted(),
        unanswered: outcome.status().is_none(),
        tried: Tried {
            status: outcome.status(),
            latency_ms,
        },
        error: outcome.describe(),
    })
}

/// Writes how a try ended, and counts it on the subscription.
async fn settle(
    ports: &impl WebhookPorts,
    tenant: &Tenant,
    delivery: &WebhookDelivery,
    attempt: &Attempt,
    now: Timestamp,
) -> laravel::Result<WebhookStatus> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports
            .subscriptions()
            .tried(scope, delivery.subscription_id, attempt.accepted)
            .await?;
        if attempt.accepted {
            ports
                .webhooks()
                .accepted(scope, delivery.id, now, &attempt.tried)
                .await?;

            return Ok(WebhookStatus::Accepted);
        }
        if let Some(minutes) = wait_after(delivery.attempts) {
            ports
                .webhooks()
                .retry_at(
                    scope,
                    delivery.id,
                    now + minutes.minutes(),
                    &attempt.tried,
                    &attempt.error,
                )
                .await?;

            return Ok(WebhookStatus::Pending);
        }
        ports
            .webhooks()
            .give_up(scope, delivery.id, now, &attempt.tried, &attempt.error)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::WebhookFailed,
            subject: format!("webhook_delivery:{}", delivery.id),
            meta: json!({
                "attempts": delivery.attempts,
                "event": delivery.event_name,
                "event_id": delivery.event_id,
                "status": attempt.tried.status,
                "subscription": delivery.subscription_id,
            }),
        };
        ports.journal().audit(tenant, None, entry).await?;

        Ok(WebhookStatus::Failed)
    })
    .await
}

/// Sends a failed delivery again, with the body and the event id it had. It is due at once, with its
/// tries counted anew.
pub async fn resend(ports: &impl WebhookPorts, tenant: &Tenant, actor: &User, id: u64) -> Done<()> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(SubscriptionRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(delivery) = ports.webhooks().find(scope, id).await? else {
            return Ok(Err(SubscriptionRefusal::UnknownDelivery));
        };
        if delivery.status != WebhookStatus::Failed {
            return Ok(Err(SubscriptionRefusal::NotFailed));
        }
        let subscription = ports.subscriptions().find(scope, delivery.subscription_id).await?;
        if !subscription.is_some_and(|subscription| subscription.active) {
            return Ok(Err(SubscriptionRefusal::Inactive));
        }
        if !ports.webhooks().requeue(scope, id, laravel::now().timestamp()).await? {
            return Ok(Err(SubscriptionRefusal::NotFailed));
        }
        let entry = AuditEntry {
            action: AuditAction::WebhookResent,
            subject: format!("webhook_delivery:{id}"),
            meta: json!({
                "event": delivery.event_name,
                "event_id": delivery.event_id,
                "subscription": delivery.subscription_id,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// The latest deliveries of one subscription, the newest first.
pub async fn history(
    ports: &impl WebhookPorts,
    tenant: &Tenant,
    actor: &User,
    subscription_id: u64,
) -> Done<Vec<WebhookDelivery>> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(SubscriptionRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    if ports.subscriptions().find(scope, subscription_id).await?.is_none() {
        return Ok(Err(SubscriptionRefusal::UnknownSubscription));
    }

    Ok(Ok(ports
        .webhooks()
        .of_subscription(scope, subscription_id, HISTORY)
        .await?))
}
