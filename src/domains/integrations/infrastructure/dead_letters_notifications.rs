//! The emails of notices that were given up on. Nothing of a notice's words or whom it is for is
//! told here.

use super::postgres_dead_letter_action_repository::record;
use crate::domains::integrations::application::ports::{Answering, DeadLetters};
use crate::domains::integrations::domain::{DeadLetter, DeadLetterRefusal, Masked, Source, mask_notice};
use crate::shared::auth::User;
use crate::shared::events::Discard;
use crate::shared::notifications::{self, FailedDelivery};
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct NotificationDeadLetters;

fn letter(delivery: &FailedDelivery) -> DeadLetter {
    DeadLetter {
        source: Source::Notification,
        id: delivery.id,
        event: delivery.kind.to_owned(),
        reference: format!("notification:{}", delivery.notification_id),
        target: Some(delivery.channel.clone()),
        attempts: u32::try_from(delivery.attempts).unwrap_or(0),
        error: delivery.error.clone(),
        failed_at: delivery.failed_at,
    }
}

impl DeadLetters for NotificationDeadLetters {
    fn failed<'a>(&'a self, tenant: &'a Tenant, limit: u64) -> Answering<'a, Vec<DeadLetter>> {
        Box::pin(async move {
            let deliveries = notifications::failed_deliveries(tenant, limit).await?;

            Ok(deliveries.iter().map(letter).collect())
        })
    }

    fn find<'a>(&'a self, tenant: &'a Tenant, id: u64) -> Answering<'a, Option<(DeadLetter, Masked)>> {
        Box::pin(async move {
            let found = notifications::failed_delivery(tenant, id).await?;

            Ok(found.map(|delivery| {
                let body = mask_notice(&delivery.channel, delivery.kind, delivery.notification_id);

                (letter(&delivery), body)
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
            let done = notifications::retry_delivery(tenant, id).await?;

            Ok(done.then_some(()).ok_or(DeadLetterRefusal::NotFailed))
        })
    }

    fn discard<'a>(&'a self, tenant: &'a Tenant, id: u64, by: &'a Discard) -> Answering<'a, Option<DeadLetter>> {
        Box::pin(async move {
            let Some(delivery) = notifications::failed_delivery(tenant, id).await? else {
                return Ok(None);
            };
            if !notifications::discard_delivery(tenant, id).await? {
                return Ok(None);
            }
            let letter = letter(&delivery);
            record(TenantScope::of(tenant), &letter, by).await?;

            Ok(Some(letter))
        })
    }
}
