//! The reports sent in that are dead. One that is played again is processed by the next turn of
//! `integrations:process-inbox`, from its first try.

use laravel::db;
use laravel::model::update;
use laravel::time::Timestamp;
use serde_json::Value;

use super::postgres_dead_letter_action_repository::record;
use super::records::InboxEventRow as Row;
use crate::domains::integrations::application::ports::{Answering, DeadLetters};
use crate::domains::integrations::domain::{DeadLetter, DeadLetterRefusal, InboxStatus, Masked, Source, mask};
use crate::shared::auth::User;
use crate::shared::events::Discard;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct InboxDeadLetters;

/// Not an event of the catalog, so that nothing of what was sent in is shown.
const SENT_IN: &str = "webhook masuk";

fn dead_of(scope: TenantScope) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::status.eq(InboxStatus::Dead.as_str().to_owned())
}

async fn one(scope: TenantScope, id: u64) -> laravel::Result<Option<Row>> {
    Row::query().filter(dead_of(scope) & Row::id.eq(id)).first().await
}

fn letter(row: &Row) -> DeadLetter {
    DeadLetter {
        source: Source::Inbox,
        id: row.id,
        event: SENT_IN.to_owned(),
        reference: row.event_id.clone(),
        target: Some(row.consumer.clone()),
        attempts: u32::try_from(row.attempts).unwrap_or(0),
        error: row.error.clone(),
        failed_at: row.dead_at.unwrap_or(row.received_at),
    }
}

impl DeadLetters for InboxDeadLetters {
    fn failed<'a>(&'a self, tenant: &'a Tenant, limit: u64) -> Answering<'a, Vec<DeadLetter>> {
        Box::pin(async move {
            let rows = Row::query()
                .filter(dead_of(TenantScope::of(tenant)))
                .order_by(Row::dead_at.desc())
                .order_by(Row::id.desc())
                .limit(limit)
                .get()
                .await?;

            Ok(rows.iter().map(letter).collect())
        })
    }

    fn find<'a>(&'a self, tenant: &'a Tenant, id: u64) -> Answering<'a, Option<(DeadLetter, Masked)>> {
        Box::pin(async move {
            let found = one(TenantScope::of(tenant), id).await?;

            Ok(found.map(|row| {
                let letter = letter(&row);
                let body: Value = serde_json::from_str(&row.payload.into_inner()).unwrap_or_default();

                (letter, mask(SENT_IN, &body))
            }))
        })
    }

    fn resend<'a>(
        &'a self,
        tenant: &'a Tenant,
        _actor: &'a User,
        id: u64,
    ) -> Answering<'a, Result<(), DeadLetterRefusal>> {
        Box::pin(async move {
            let scope = TenantScope::of(tenant);
            let written = update!(Row::query().filter(dead_of(scope) & Row::id.eq(id)) {
                status: InboxStatus::Received.as_str().to_owned(),
                attempts: 0,
                next_attempt_at: Some(laravel::now().timestamp()),
                dead_at: None::<Timestamp>,
            })
            .await?;

            Ok((written > 0).then_some(()).ok_or(DeadLetterRefusal::NotFailed))
        })
    }

    fn discard<'a>(&'a self, tenant: &'a Tenant, id: u64, by: &'a Discard) -> Answering<'a, Option<DeadLetter>> {
        Box::pin(async move {
            let scope = TenantScope::of(tenant);
            let Some(row) = one(scope, id).await? else {
                return Ok(None);
            };
            let marked = update!(Row::query().filter(dead_of(scope) & Row::id.eq(id)) {
                status: InboxStatus::Discarded.as_str().to_owned(),
            })
            .await?;
            if marked == 0 {
                return Ok(None);
            }
            let letter = letter(&row);
            record(scope, &letter, by).await?;

            Ok(Some(letter))
        })
    }
}
