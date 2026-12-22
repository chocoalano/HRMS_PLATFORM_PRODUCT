//! Deliveries to subscribers in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::WebhookDeliveryRow as Row;
use crate::domains::integrations::domain::repositories::WebhookRepository;
use crate::domains::integrations::domain::webhook_delivery::Held;
use crate::domains::integrations::domain::{NewWebhook, Tried, WebhookDelivery, WebhookStatus};
use crate::shared::tenancy::TenantScope;

pub struct PostgresWebhookDeliveryRepository;

fn mine(scope: TenantScope, id: u64) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::id.eq(id)
}

fn of(scope: TenantScope, subscription_id: u64) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::subscription_id.eq(subscription_id)
}

fn pending() -> db::Condition {
    Row::status.eq(WebhookStatus::Pending.as_str().to_owned())
}

fn due_at(now: Timestamp) -> db::Condition {
    pending() & (Row::next_attempt_at.is_null() | Row::next_attempt_at.le(now))
}

impl WebhookRepository for PostgresWebhookDeliveryRepository {
    async fn add(&self, scope: TenantScope, new: &NewWebhook) -> laravel::Result<bool> {
        // Asked first: a clash inside a transaction would abort it. The relay's lock serialises.
        let there = of(scope, new.subscription_id) & Row::event_id.eq(new.event_id.clone());
        if Row::query().filter(there).first().await?.is_some() {
            return Ok(false);
        }
        create!(Row {
            tenant_id: scope.id(),
            subscription_id: new.subscription_id,
            event_id: new.event_id.clone(),
            event_name: new.event_name.clone(),
            body: new.body.clone(),
            correlation_id: new.correlation_id.clone(),
            status: WebhookStatus::Pending.as_str().to_owned(),
            attempts: 0,
            resends: 0,
            next_attempt_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(true)
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<WebhookDelivery>> {
        Ok(Row::query()
            .filter(mine(scope, id))
            .first()
            .await?
            .map(WebhookDelivery::from))
    }

    async fn of_subscription(
        &self,
        scope: TenantScope,
        subscription_id: u64,
        limit: u64,
    ) -> laravel::Result<Vec<WebhookDelivery>> {
        let rows = Row::query()
            .filter(of(scope, subscription_id))
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(WebhookDelivery::from).collect())
    }

    async fn due(
        &self,
        scope: TenantScope,
        subscription_id: u64,
        now: Timestamp,
        limit: u64,
    ) -> laravel::Result<Vec<u64>> {
        let rows = Row::query()
            .filter(of(scope, subscription_id) & due_at(now))
            .order_by(Row::id.asc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(|row| row.id).collect())
    }

    async fn claim(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        until: Timestamp,
    ) -> laravel::Result<Option<WebhookDelivery>> {
        let Some(row) = Row::query().filter(mine(scope, id) & due_at(now)).first().await? else {
            return Ok(None);
        };
        // Whoever changes `attempts` first has the try; the other finds nothing to change.
        let untaken = mine(scope, id) & pending() & Row::attempts.eq(row.attempts);
        let taken = update!(Row::query().filter(untaken) {
            attempts: row.attempts + 1,
            last_attempt_at: Some(now),
            next_attempt_at: Some(until),
        })
        .await?;
        if taken == 0 {
            return Ok(None);
        }

        Ok(Some(WebhookDelivery {
            attempts: u32::try_from(row.attempts + 1).unwrap_or(1),
            ..WebhookDelivery::from(row)
        }))
    }

    async fn accepted(&self, scope: TenantScope, id: u64, now: Timestamp, tried: &Tried) -> laravel::Result<()> {
        update!(Row::query().filter(mine(scope, id)) {
            status: WebhookStatus::Accepted.as_str().to_owned(),
            accepted_at: Some(now),
            next_attempt_at: None::<Timestamp>,
            last_status: tried.status,
            last_latency_ms: tried.latency_ms,
            last_error: None::<String>,
            failed_at: None::<Timestamp>,
        })
        .await?;

        Ok(())
    }

    async fn retry_at(
        &self,
        scope: TenantScope,
        id: u64,
        at: Timestamp,
        tried: &Tried,
        error: &str,
    ) -> laravel::Result<()> {
        update!(Row::query().filter(mine(scope, id) & pending()) {
            next_attempt_at: Some(at),
            last_status: tried.status,
            last_latency_ms: tried.latency_ms,
            last_error: Some(error.to_owned()),
        })
        .await?;

        Ok(())
    }

    async fn give_up(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        tried: &Tried,
        error: &str,
    ) -> laravel::Result<()> {
        update!(Row::query().filter(mine(scope, id) & pending()) {
            status: WebhookStatus::Failed.as_str().to_owned(),
            next_attempt_at: None::<Timestamp>,
            failed_at: Some(now),
            last_status: tried.status,
            last_latency_ms: tried.latency_ms,
            last_error: Some(error.to_owned()),
        })
        .await?;

        Ok(())
    }

    async fn requeue(&self, scope: TenantScope, id: u64, now: Timestamp) -> laravel::Result<bool> {
        let failed = WebhookStatus::Failed.as_str().to_owned();
        let Some(row) = Row::query()
            .filter(mine(scope, id) & Row::status.eq(failed.clone()))
            .first()
            .await?
        else {
            return Ok(false);
        };
        let written = update!(Row::query().filter(mine(scope, id) & Row::status.eq(failed)) {
            status: WebhookStatus::Pending.as_str().to_owned(),
            attempts: 0,
            resends: row.resends + 1,
            next_attempt_at: Some(now),
            failed_at: None::<Timestamp>,
        })
        .await?;

        Ok(written > 0)
    }

    async fn held(&self, scope: TenantScope, subscription_id: u64, event_ids: &[String]) -> laravel::Result<Vec<Held>> {
        if event_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for chunk in event_ids.chunks(5_000) {
            let rows = Row::query()
                .filter(of(scope, subscription_id) & Row::event_id.is_in(chunk.to_vec()))
                .get()
                .await?;
            found.extend(rows.into_iter().map(|row| Held {
                id: row.id,
                event_id: row.event_id,
                status: WebhookStatus::parse(&row.status).unwrap_or(WebhookStatus::Failed),
            }));
        }

        Ok(found)
    }

    async fn redeliver(&self, scope: TenantScope, id: u64, now: Timestamp) -> laravel::Result<bool> {
        let Some(row) = Row::query().filter(mine(scope, id)).first().await? else {
            return Ok(false);
        };
        let again = [WebhookStatus::Accepted, WebhookStatus::Failed].map(|status| status.as_str().to_owned());
        if !again.contains(&row.status) {
            return Ok(false);
        }
        // Compare-and-set on what was read: a try that settled meanwhile is not overwritten.
        let unchanged = mine(scope, id) & Row::status.eq(row.status.clone()) & Row::resends.eq(row.resends);
        let written = update!(Row::query().filter(unchanged) {
            status: WebhookStatus::Pending.as_str().to_owned(),
            attempts: 0,
            resends: row.resends + 1,
            next_attempt_at: Some(now),
            failed_at: None::<Timestamp>,
            accepted_at: None::<Timestamp>,
        })
        .await?;

        Ok(written > 0)
    }
}
