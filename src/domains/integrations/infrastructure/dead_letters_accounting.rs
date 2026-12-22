//! The deliveries to the accounting system that failed.

use laravel::db;
use laravel::model::update;
use serde_json::Value;

use super::postgres_dead_letter_action_repository::record;
use super::records::AccountingDelivery as Row;
use crate::domains::integrations::application::ports::{Answering, DeadLetters};
use crate::domains::integrations::application::services::deliver_events;
use crate::domains::integrations::domain::{DeadLetter, DeadLetterRefusal, DeliveryStatus, Masked, Source, mask};
use crate::domains::integrations::ports;
use crate::shared::auth::User;
use crate::shared::events::Discard;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct AccountingDeadLetters;

fn failed_of(scope: TenantScope) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::status.eq(DeliveryStatus::Failed)
}

async fn one(scope: TenantScope, id: u64) -> laravel::Result<Option<Row>> {
    Row::query().filter(failed_of(scope) & Row::id.eq(id)).first().await
}

fn letter(row: &Row) -> DeadLetter {
    DeadLetter {
        source: Source::Accounting,
        id: row.id,
        event: row.event_name.clone(),
        reference: row.idempotency_key.clone(),
        target: None,
        attempts: u32::try_from(row.attempts).unwrap_or(0),
        error: row.last_error.clone(),
        failed_at: row.failed_at.unwrap_or(row.created_at),
    }
}

impl DeadLetters for AccountingDeadLetters {
    fn failed<'a>(&'a self, tenant: &'a Tenant, limit: u64) -> Answering<'a, Vec<DeadLetter>> {
        Box::pin(async move {
            let rows = Row::query()
                .filter(failed_of(TenantScope::of(tenant)))
                .order_by(Row::failed_at.desc())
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
                let body: Value = serde_json::from_str(&row.body).unwrap_or_default();

                (letter(&row), mask(&row.event_name, &body["payload"]))
            }))
        })
    }

    fn resend<'a>(
        &'a self,
        tenant: &'a Tenant,
        actor: &'a User,
        id: u64,
    ) -> Answering<'a, Result<(), DeadLetterRefusal>> {
        Box::pin(async move {
            let resent = deliver_events::resend(&ports(), tenant, actor, id).await?;

            Ok(resent.map_err(|_| DeadLetterRefusal::NotFailed))
        })
    }

    fn discard<'a>(&'a self, tenant: &'a Tenant, id: u64, by: &'a Discard) -> Answering<'a, Option<DeadLetter>> {
        Box::pin(async move {
            let scope = TenantScope::of(tenant);
            let Some(row) = one(scope, id).await? else {
                return Ok(None);
            };
            let marked = update!(Row::query().filter(failed_of(scope) & Row::id.eq(id)) {
                status: DeliveryStatus::Discarded,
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
