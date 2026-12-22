//! The inbox in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::InboxEventRow as Row;
use crate::domains::integrations::domain::repositories::InboxRepository;
use crate::domains::integrations::domain::{InboxEvent, InboxStatus, NewInbox};
use crate::shared::tenancy::TenantScope;

pub struct PostgresInboxRepository;

fn mine(scope: TenantScope, id: u64) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::id.eq(id)
}

fn status(status: InboxStatus) -> db::Condition {
    Row::status.eq(status.as_str().to_owned())
}

/// Not finished: one that is being processed is taken up again when its lease is over.
fn open() -> db::Condition {
    status(InboxStatus::Received) | status(InboxStatus::Failed) | status(InboxStatus::Processing)
}

fn due_at(now: Timestamp) -> db::Condition {
    open() & (Row::next_attempt_at.is_null() | Row::next_attempt_at.le(now))
}

/// Still held by the try numbered `attempts`.
fn held(scope: TenantScope, id: u64, attempts: u32) -> db::Condition {
    let attempts = i32::try_from(attempts).unwrap_or(i32::MAX);

    mine(scope, id) & status(InboxStatus::Processing) & Row::attempts.eq(attempts)
}

impl InboxRepository for PostgresInboxRepository {
    async fn add(&self, scope: TenantScope, new: &NewInbox, now: Timestamp) -> laravel::Result<Option<u64>> {
        // Its own transaction, a savepoint inside another, so that a clash leaves the caller's usable.
        let stored = db::transaction(async |_| {
            let row = create!(Row {
                tenant_id: scope.id(),
                consumer: new.consumer.clone(),
                provider: new.provider.clone(),
                event_id: new.event_id.clone(),
                status: InboxStatus::Received.as_str().to_owned(),
                attempts: 0,
                payload: new.payload.clone(),
                correlation_id: Some(new.correlation_id.clone()),
                received_at: now,
                next_attempt_at: Some(now),
            })
            .await?;

            Ok(row.id)
        })
        .await;

        match stored {
            Ok(id) => Ok(Some(id)),
            Err(error) if db::is_unique_violation(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<InboxEvent>> {
        Ok(Row::query()
            .filter(mine(scope, id))
            .first()
            .await?
            .map(InboxEvent::from))
    }

    async fn due(&self, scope: TenantScope, now: Timestamp, limit: u64) -> laravel::Result<Vec<u64>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & due_at(now))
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
    ) -> laravel::Result<Option<InboxEvent>> {
        let Some(row) = Row::query().filter(mine(scope, id) & due_at(now)).first().await? else {
            return Ok(None);
        };
        // Whoever changes `attempts` first has the try; the other finds nothing to change.
        let untaken = mine(scope, id) & open() & Row::attempts.eq(row.attempts);
        let taken = update!(Row::query().filter(untaken) {
            status: InboxStatus::Processing.as_str().to_owned(),
            attempts: row.attempts + 1,
            last_attempt_at: Some(now),
            next_attempt_at: Some(until),
        })
        .await?;
        if taken == 0 {
            return Ok(None);
        }
        let event = InboxEvent::from(row);

        Ok(Some(InboxEvent {
            status: InboxStatus::Processing,
            attempts: event.attempts + 1,
            next_attempt_at: Some(until),
            ..event
        }))
    }

    async fn processed(
        &self,
        scope: TenantScope,
        id: u64,
        attempts: u32,
        result: &str,
        now: Timestamp,
    ) -> laravel::Result<bool> {
        let written = update!(Row::query().filter(held(scope, id, attempts)) {
            status: InboxStatus::Processed.as_str().to_owned(),
            result: Some(result.to_owned()),
            error: None::<String>,
            processed_at: Some(now),
            next_attempt_at: None::<Timestamp>,
        })
        .await?;

        Ok(written > 0)
    }

    async fn retry_at(
        &self,
        scope: TenantScope,
        id: u64,
        attempts: u32,
        at: Timestamp,
        error: &str,
    ) -> laravel::Result<bool> {
        let written = update!(Row::query().filter(held(scope, id, attempts)) {
            status: InboxStatus::Failed.as_str().to_owned(),
            error: Some(error.to_owned()),
            next_attempt_at: Some(at),
        })
        .await?;

        Ok(written > 0)
    }

    async fn dead(
        &self,
        scope: TenantScope,
        id: u64,
        attempts: u32,
        now: Timestamp,
        error: &str,
    ) -> laravel::Result<bool> {
        let written = update!(Row::query().filter(held(scope, id, attempts)) {
            status: InboxStatus::Dead.as_str().to_owned(),
            error: Some(error.to_owned()),
            dead_at: Some(now),
            next_attempt_at: None::<Timestamp>,
        })
        .await?;

        Ok(written > 0)
    }
}
