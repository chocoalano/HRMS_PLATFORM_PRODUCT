//! The deliveries to subscribers that failed.

use laravel::db;
use laravel::model::update;
use serde_json::Value;

use super::postgres_dead_letter_action_repository::record;
use super::records::WebhookDeliveryRow as Row;
use crate::domains::integrations::application::ports::{Answering, DeadLetters};
use crate::domains::integrations::application::services::deliver_webhooks;
use crate::domains::integrations::domain::{
    DeadLetter, DeadLetterRefusal, Masked, Source, SubscriptionRefusal, WebhookStatus, mask,
};
use crate::domains::integrations::webhook_ports;
use crate::shared::auth::User;
use crate::shared::events::Discard;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct WebhookDeadLetters;

fn failed_of(scope: TenantScope) -> db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::status.eq(WebhookStatus::Failed.as_str().to_owned())
}

async fn one(scope: TenantScope, id: u64) -> laravel::Result<Option<Row>> {
    Row::query().filter(failed_of(scope) & Row::id.eq(id)).first().await
}

fn letter(row: &Row) -> DeadLetter {
    DeadLetter {
        source: Source::Webhook,
        id: row.id,
        event: row.event_name.clone(),
        reference: row.event_id.clone(),
        target: Some(row.subscription_id.to_string()),
        attempts: u32::try_from(row.attempts).unwrap_or(0),
        error: row.last_error.clone(),
        failed_at: row.failed_at.unwrap_or(row.created_at),
    }
}

impl DeadLetters for WebhookDeadLetters {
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
            let resent = deliver_webhooks::resend(&webhook_ports(), tenant, actor, id).await?;

            Ok(resent.map_err(|refusal| match refusal {
                SubscriptionRefusal::Inactive => DeadLetterRefusal::Inactive,
                SubscriptionRefusal::NotAllowed => DeadLetterRefusal::NotAllowed,
                _ => DeadLetterRefusal::NotFailed,
            }))
        })
    }

    fn discard<'a>(&'a self, tenant: &'a Tenant, id: u64, by: &'a Discard) -> Answering<'a, Option<DeadLetter>> {
        Box::pin(async move {
            let scope = TenantScope::of(tenant);
            let Some(row) = one(scope, id).await? else {
                return Ok(None);
            };
            let marked = update!(Row::query().filter(failed_of(scope) & Row::id.eq(id)) {
                status: WebhookStatus::Discarded.as_str().to_owned(),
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
