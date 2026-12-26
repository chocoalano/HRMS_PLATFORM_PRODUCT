//! What the health of the connections is read from: the integrations' own tables, and the counts
//! that the outbox, the notices, the accounts, and the attendance machines tell of themselves. Only
//! counts and times leave here, never a body, an address, or a secret.

use laravel::time::Timestamp;

use super::records::{
    AccountingDelivery as AccountingRow, AccountingEndpoint, InboxEventRow as InboxRow,
    IntegrationSubscription as SubscriptionRow, WebhookDeliveryRow as WebhookRow,
};
use crate::domains::attendance::{self, machine_activity};
use crate::domains::integrations::application::ports::{Consumers, HealthProbes};
use crate::domains::integrations::domain::health::{LATENCY_SAMPLES, Sample, Seen, Watched};
use crate::domains::integrations::domain::{DeliveryStatus, InboxStatus, WebhookStatus};
use crate::domains::integrations::infrastructure::registered_consumers::RegisteredConsumers;
use crate::shared::auth::access::{self, AccountCounts};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::shared::{events, notifications};

pub struct PostgresHealthProbes;

/// A sample of what was tried in the window: what did not end well is what was not accepted.
fn sample(
    oldest_waiting_at: Option<Timestamp>,
    tried: u64,
    accepted: u64,
    latencies_ms: Vec<i32>,
    last_success_at: Option<Timestamp>,
) -> Sample {
    Sample {
        configured: true,
        oldest_waiting_at,
        tried,
        errors: tried.saturating_sub(accepted),
        latencies_ms,
        last_success_at,
    }
}

async fn of_subscription(scope: TenantScope, id: u64, since: Timestamp) -> laravel::Result<Sample> {
    let mine = WebhookRow::tenant_id.eq(scope.id()) & WebhookRow::subscription_id.eq(id);
    let tried_in_window = mine.clone() & WebhookRow::last_attempt_at.ge(since);
    let oldest = WebhookRow::query()
        .filter(mine.clone() & WebhookRow::status.eq(WebhookStatus::Pending.as_str().to_owned()))
        .order_by(WebhookRow::created_at.asc())
        .first()
        .await?;
    let tried = WebhookRow::query().filter(tried_in_window.clone()).count().await?;
    let accepted = WebhookRow::query()
        .filter(tried_in_window.clone() & WebhookRow::status.eq(WebhookStatus::Accepted.as_str().to_owned()))
        .count()
        .await?;
    let timed = WebhookRow::query()
        .filter(tried_in_window & WebhookRow::last_latency_ms.is_not_null())
        .order_by(WebhookRow::id.desc())
        .limit(LATENCY_SAMPLES)
        .get()
        .await?;
    let last = WebhookRow::query()
        .filter(mine & WebhookRow::accepted_at.is_not_null())
        .order_by(WebhookRow::accepted_at.desc())
        .first()
        .await?;

    Ok(sample(
        oldest.map(|row| row.created_at),
        tried,
        accepted,
        timed.into_iter().filter_map(|row| row.last_latency_ms).collect(),
        last.and_then(|row| row.accepted_at),
    ))
}

impl HealthProbes for PostgresHealthProbes {
    async fn outbox(&self, scope: TenantScope, since: Timestamp) -> laravel::Result<Sample> {
        let state = events::queue_state(scope, since).await?;

        Ok(Sample {
            configured: events::webhook_configured(),
            oldest_waiting_at: state.oldest_waiting_at,
            tried: state.published + state.failed,
            errors: state.failed,
            latencies_ms: Vec::new(),
            last_success_at: state.last_published_at,
        })
    }

    async fn subscriptions(&self, scope: TenantScope, since: Timestamp) -> laravel::Result<Vec<Watched>> {
        let on = SubscriptionRow::query()
            .filter(SubscriptionRow::tenant_id.eq(scope.id()) & SubscriptionRow::active.eq(true))
            .order_by(SubscriptionRow::id.asc())
            .get()
            .await?;
        let mut watched = Vec::with_capacity(on.len());
        for row in on {
            watched.push(Watched {
                id: row.id,
                name: row.name,
                sample: of_subscription(scope, row.id, since).await?,
            });
        }

        Ok(watched)
    }

    async fn accounting(&self, scope: TenantScope, since: Timestamp) -> laravel::Result<Sample> {
        let configured = AccountingEndpoint::query()
            .filter(AccountingEndpoint::tenant_id.eq(scope.id()) & AccountingEndpoint::active.eq(true))
            .exists()
            .await?;
        if !configured {
            return Ok(Sample::default());
        }
        let mine = AccountingRow::tenant_id.eq(scope.id());
        // A delivery called off is not a failure of the receiver.
        let tried_in_window = mine.clone()
            & AccountingRow::last_attempt_at.ge(since)
            & !AccountingRow::status.eq(DeliveryStatus::Cancelled);
        let oldest = AccountingRow::query()
            .filter(mine.clone() & AccountingRow::status.eq(DeliveryStatus::Pending))
            .order_by(AccountingRow::created_at.asc())
            .first()
            .await?;
        let tried = AccountingRow::query().filter(tried_in_window.clone()).count().await?;
        let accepted = AccountingRow::query()
            .filter(tried_in_window.clone() & AccountingRow::status.eq(DeliveryStatus::Accepted))
            .count()
            .await?;
        let timed = AccountingRow::query()
            .filter(tried_in_window & AccountingRow::last_latency_ms.is_not_null())
            .order_by(AccountingRow::id.desc())
            .limit(LATENCY_SAMPLES)
            .get()
            .await?;
        let last = AccountingRow::query()
            .filter(mine & AccountingRow::accepted_at.is_not_null())
            .order_by(AccountingRow::accepted_at.desc())
            .first()
            .await?;

        Ok(sample(
            oldest.map(|row| row.created_at),
            tried,
            accepted,
            timed.into_iter().filter_map(|row| row.last_latency_ms).collect(),
            last.and_then(|row| row.accepted_at),
        ))
    }

    async fn inbox(&self, scope: TenantScope, since: Timestamp) -> laravel::Result<Sample> {
        let taking = RegisteredConsumers
            .all()
            .await?
            .iter()
            .any(|consumer| !consumer.secret().is_empty());
        if !taking {
            return Ok(Sample::default());
        }
        let mine = InboxRow::tenant_id.eq(scope.id());
        let waiting = [InboxStatus::Received, InboxStatus::Processing, InboxStatus::Failed]
            .map(|status| status.as_str().to_owned())
            .to_vec();
        let oldest = InboxRow::query()
            .filter(mine.clone() & InboxRow::status.is_in(waiting))
            .order_by(InboxRow::received_at.asc())
            .first()
            .await?;
        let tried_in_window = mine.clone() & InboxRow::last_attempt_at.ge(since);
        let tried = InboxRow::query().filter(tried_in_window.clone()).count().await?;
        let processed = InboxRow::query()
            .filter(tried_in_window & InboxRow::status.eq(InboxStatus::Processed.as_str().to_owned()))
            .count()
            .await?;
        let last = InboxRow::query()
            .filter(mine & InboxRow::processed_at.is_not_null())
            .order_by(InboxRow::processed_at.desc())
            .first()
            .await?;

        Ok(sample(
            oldest.map(|row| row.received_at),
            tried,
            processed,
            Vec::new(),
            last.and_then(|row| row.processed_at),
        ))
    }

    async fn machines(&self, scope: TenantScope) -> laravel::Result<Vec<Seen>> {
        let machines = machine_activity::of(&attendance::ports(), scope).await?;

        Ok(machines
            .into_iter()
            .map(|machine| Seen {
                name: machine.name,
                last_seen_at: machine.last_seen_at,
            })
            .collect())
    }

    async fn email(&self, tenant: &Tenant, since: Timestamp) -> laravel::Result<Sample> {
        if !notifications::mail_configured() {
            return Ok(Sample::default());
        }
        let state = notifications::queue_state(tenant, since).await?;

        Ok(sample(
            state.oldest_waiting_at,
            state.sent + state.failed,
            state.sent,
            Vec::new(),
            state.last_sent_at,
        ))
    }

    async fn accounts_put_aside(&self, scope: TenantScope) -> laravel::Result<AccountCounts> {
        access::account_counts(scope).await
    }
}
