//! What a person set aside among the deliveries that failed, and the events of the outbox the relay
//! gave up on: sent again, or set aside for good. Every function works in the tenant in use.

use laravel::db;
use laravel::model::{create, model, update};
use laravel::time::Timestamp;

use super::OutboxEvent;
use crate::shared::tenancy::TenantScope;

/// The outbox, as a source of failed deliveries.
pub const OUTBOX: &str = "outbox";

/// One item set aside. The item stays where it was.
#[model]
pub struct DeadLetterAction {
    pub id: u64,
    pub tenant_id: u64,
    pub source: String,
    pub item_id: u64,
    /// The event id or the key the item is known by.
    pub reference: String,
    pub reason: String,
    pub actor_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Who sets an item aside, and why.
#[derive(Clone, Debug)]
pub struct Discard {
    pub reason: String,
    pub actor_sub: String,
}

/// Writes down that an item was set aside. Call it in the transaction that marks the item.
pub async fn record_discard(
    scope: TenantScope,
    source: &str,
    item_id: u64,
    reference: &str,
    by: &Discard,
) -> laravel::Result<()> {
    create!(DeadLetterAction {
        tenant_id: scope.id(),
        source: source.to_owned(),
        item_id: item_id,
        reference: reference.chars().take(160).collect::<String>(),
        reason: by.reason.clone(),
        actor_sub: by.actor_sub.clone(),
    })
    .await?;

    Ok(())
}

/// The numbers set aside from one source.
pub async fn discarded_ids(scope: TenantScope, source: &str) -> laravel::Result<Vec<u64>> {
    let actions = DeadLetterAction::query()
        .filter(DeadLetterAction::tenant_id.eq(scope.id()) & DeadLetterAction::source.eq(source.to_owned()))
        .get()
        .await?;

    Ok(actions.into_iter().map(|action| action.item_id).collect())
}

fn given_up(scope: TenantScope, aside: Vec<u64>) -> db::Condition {
    OutboxEvent::tenant_id.eq(scope.id())
        & OutboxEvent::failed_at.is_not_null()
        & OutboxEvent::published_at.is_null()
        & OutboxEvent::id.is_not_in(aside)
}

/// The events the relay gave up on and nobody set aside, the latest first.
pub async fn failed_events(scope: TenantScope, limit: u64) -> laravel::Result<Vec<OutboxEvent>> {
    let aside = discarded_ids(scope, OUTBOX).await?;

    OutboxEvent::query()
        .filter(given_up(scope, aside))
        .order_by(OutboxEvent::failed_at.desc())
        .order_by(OutboxEvent::id.desc())
        .limit(limit)
        .get()
        .await
}

/// One of them.
pub async fn failed_event(scope: TenantScope, id: u64) -> laravel::Result<Option<OutboxEvent>> {
    let aside = discarded_ids(scope, OUTBOX).await?;

    OutboxEvent::query()
        .filter(given_up(scope, aside) & OutboxEvent::id.eq(id))
        .first()
        .await
}

/// The same, with the row locked until the transaction ends. It is locked first and looked for
/// afterwards, so that what was decided about it meanwhile is seen.
async fn hold(scope: TenantScope, id: u64) -> laravel::Result<Option<OutboxEvent>> {
    OutboxEvent::query()
        .filter(OutboxEvent::tenant_id.eq(scope.id()) & OutboxEvent::id.eq(id))
        .lock_for_update()
        .first()
        .await?;

    failed_event(scope, id).await
}

/// Puts one back in line with its tries counted anew. `false` when it is not one of them.
pub async fn retry_event(scope: TenantScope, id: u64) -> laravel::Result<bool> {
    db::transaction(async |_| {
        if hold(scope, id).await?.is_none() {
            return Ok(false);
        }
        update!(OutboxEvent::query().filter(OutboxEvent::id.eq(id)) {
            attempts: 0,
            next_attempt_at: None,
            failed_at: None,
        })
        .await?;

        Ok(true)
    })
    .await
}

/// Sets one aside for good: the row is left as it is, and what is written beside it keeps it out of
/// every retry. `None` when it is not one of them.
pub async fn discard_event(scope: TenantScope, id: u64, by: &Discard) -> laravel::Result<Option<OutboxEvent>> {
    db::transaction(async |_| {
        let Some(event) = hold(scope, id).await? else {
            return Ok(None);
        };
        record_discard(scope, OUTBOX, id, &event.event_id, by).await?;

        Ok(Some(event))
    })
    .await
}
