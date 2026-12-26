//! Deliveries to the accounting system in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::AccountingDelivery as Row;
use crate::domains::integrations::domain::repositories::DeliveryRepository;
use crate::domains::integrations::domain::{Delivery, DeliveryStatus, Outgoing};
use crate::shared::tenancy::TenantScope;

pub struct PostgresDeliveryRepository;

fn mine(scope: TenantScope, id: u64) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::id.eq(id)
}

impl DeliveryRepository for PostgresDeliveryRepository {
    async fn add(&self, scope: TenantScope, outgoing: &Outgoing) -> laravel::Result<bool> {
        // Asked first: a clash inside a transaction would abort it. Whoever calls serialises by period.
        if self.by_key(scope, &outgoing.idempotency_key).await?.is_some() {
            return Ok(false);
        }
        let made = create!(Row {
            tenant_id: scope.id(),
            event_name: outgoing.event_name.clone(),
            idempotency_key: outgoing.idempotency_key.clone(),
            subject: outgoing.subject.clone(),
            body: outgoing.body.clone(),
            correlation_id: outgoing.correlation_id.clone(),
            status: DeliveryStatus::Pending,
            attempts: 0,
            resends: 0,
            next_attempt_at: Some(laravel::now().timestamp()),
        })
        .await;

        match made {
            Ok(_) => Ok(true),
            // The same key is the same delivery.
            Err(error) if db::is_unique_violation(&error) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn delivery(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Delivery>> {
        Ok(Row::query().filter(mine(scope, id)).first().await?.map(Delivery::from))
    }

    async fn by_key(&self, scope: TenantScope, key: &str) -> laravel::Result<Option<Delivery>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::idempotency_key.eq(key.to_owned()))
            .first()
            .await?;

        Ok(row.map(Delivery::from))
    }

    async fn by_correlation(&self, scope: TenantScope, correlation_id: &str) -> laravel::Result<Vec<Delivery>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::correlation_id.eq(correlation_id.to_owned()))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Delivery::from).collect())
    }

    async fn recent(&self, scope: TenantScope, limit: u64) -> laravel::Result<Vec<Delivery>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(Delivery::from).collect())
    }

    async fn due(&self, scope: TenantScope, now: Timestamp, limit: u64) -> laravel::Result<Vec<u64>> {
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::status.eq(DeliveryStatus::Pending)
                    & (Row::next_attempt_at.is_null() | Row::next_attempt_at.le(now)),
            )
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
    ) -> laravel::Result<Option<Delivery>> {
        let Some(row) = Row::query()
            .filter(
                mine(scope, id)
                    & Row::status.eq(DeliveryStatus::Pending)
                    & (Row::next_attempt_at.is_null() | Row::next_attempt_at.le(now)),
            )
            .first()
            .await?
        else {
            return Ok(None);
        };
        // Whoever changes `attempts` first has the try; the other finds nothing to change.
        let untaken = mine(scope, id) & Row::status.eq(DeliveryStatus::Pending) & Row::attempts.eq(row.attempts);
        let taken = update!(Row::query().filter(untaken) {
            attempts: row.attempts + 1,
            last_attempt_at: Some(now),
            next_attempt_at: Some(until),
        })
        .await?;
        if taken == 0 {
            return Ok(None);
        }

        Ok(Some(Delivery {
            attempts: u32::try_from(row.attempts + 1).unwrap_or(1),
            ..Delivery::from(row)
        }))
    }

    async fn accepted(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        status: i32,
        latency_ms: Option<i32>,
    ) -> laravel::Result<()> {
        update!(Row::query().filter(mine(scope, id)) {
            status: DeliveryStatus::Accepted,
            accepted_at: Some(now),
            next_attempt_at: None::<Timestamp>,
            last_status: Some(status),
            last_latency_ms: latency_ms,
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
        status: Option<i32>,
        latency_ms: Option<i32>,
        error: &str,
    ) -> laravel::Result<bool> {
        let waiting = mine(scope, id) & Row::status.eq(DeliveryStatus::Pending);
        let written = update!(Row::query().filter(waiting) {
            next_attempt_at: Some(at),
            last_status: status,
            last_latency_ms: latency_ms,
            last_error: Some(error.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn give_up(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        status: Option<i32>,
        latency_ms: Option<i32>,
        error: &str,
    ) -> laravel::Result<bool> {
        let waiting = mine(scope, id) & Row::status.eq(DeliveryStatus::Pending);
        let written = update!(Row::query().filter(waiting) {
            status: DeliveryStatus::Failed,
            next_attempt_at: None::<Timestamp>,
            failed_at: Some(now),
            last_status: status,
            last_latency_ms: latency_ms,
            last_error: Some(error.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn requeue(&self, scope: TenantScope, id: u64, now: Timestamp) -> laravel::Result<bool> {
        let Some(row) = Row::query()
            .filter(mine(scope, id) & Row::status.eq(DeliveryStatus::Failed))
            .first()
            .await?
        else {
            return Ok(false);
        };
        let held = mine(scope, id) & Row::status.eq(DeliveryStatus::Failed);
        let written = update!(Row::query().filter(held) {
            status: DeliveryStatus::Pending,
            attempts: 0,
            resends: row.resends + 1,
            next_attempt_at: Some(now),
            failed_at: None::<Timestamp>,
        })
        .await?;

        Ok(written > 0)
    }

    async fn cancel(&self, scope: TenantScope, key: &str) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id())
            & Row::idempotency_key.eq(key.to_owned())
            & (Row::status.eq(DeliveryStatus::Pending) | Row::status.eq(DeliveryStatus::Failed));
        let written = update!(Row::query().filter(held) {
            status: DeliveryStatus::Cancelled,
            next_attempt_at: None::<Timestamp>,
        })
        .await?;

        Ok(written > 0)
    }

    async fn count(&self, scope: TenantScope, status: DeliveryStatus) -> laravel::Result<u64> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::status.eq(status))
            .count()
            .await
    }
}
