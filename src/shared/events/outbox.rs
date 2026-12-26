use laravel::db::Json;
use laravel::model::{create, model};
use laravel::str;
use laravel::time::Timestamp;
use serde_json::Value;

use super::{OUTBOX, Webhook, catalog, causation_id, correlation_id, discarded_ids, version_of};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// One event waiting for, or delivered by, the relay.
#[model]
pub struct OutboxEvent {
    pub id: u64,
    pub event_id: String,
    pub tenant_id: u64,
    pub tenant_public_id: String,
    pub name: String,
    pub subject: String,
    pub payload: Json<Value>,
    pub correlation_id: Option<String>,
    /// The request behind it, which no caller chooses.
    pub causation_id: Option<String>,
    /// The number the name ends in. Empty on rows written before the envelope: read it from the name.
    pub event_version: Option<i32>,
    pub actor_sub: Option<String>,
    #[default]
    pub occurred_at: Timestamp,
    pub published_at: Option<Timestamp>,
    /// Deliveries that failed so far.
    #[default]
    pub attempts: i32,
    /// Not tried again before this.
    pub next_attempt_at: Option<Timestamp>,
    /// Set when the relay gave up; `outbox:retry` clears it.
    pub failed_at: Option<Timestamp>,
    pub last_error: Option<String>,
    /// When the subscriptions were given this event, or were found not to want it.
    pub fanned_out_at: Option<Timestamp>,
}

/// Leaves an event in the outbox of the tenant in scope. Call it in the transaction that makes the
/// change it tells of. A name that does not end in a version (`.v1`) is not an event and is refused.
/// Keys the catalog does not promise for the name are said in the log, not refused: a change of
/// shape is for the catalog to settle.
pub async fn publish(
    tenant: &Tenant,
    actor: Option<&User>,
    name: &str,
    subject: &str,
    payload: Value,
) -> laravel::Result<()> {
    let Some(version) = version_of(name) else {
        return Err(laravel::Error::msg(format!("`{name}` does not end in a version")));
    };
    let stray = catalog::undeclared_keys(name, &payload);
    if !stray.is_empty() {
        tracing::warn!(event = name, keys = ?stray, "the payload has keys the catalog does not promise");
    }
    create!(OutboxEvent {
        event_id: str::uuid().to_string(),
        tenant_id: tenant.id,
        tenant_public_id: tenant.sso_tenant_id.clone(),
        name: name.to_owned(),
        subject: subject.to_owned(),
        payload: Json(payload),
        correlation_id: Some(correlation_id()),
        causation_id: causation_id(),
        event_version: i32::try_from(version).ok(),
        actor_sub: actor.map(|user| user.sub.clone()),
    })
    .await?;

    Ok(())
}

/// The events one correlation id left, the oldest first, as many as `limit`. Only the tenant's own.
pub async fn by_correlation(scope: TenantScope, correlation_id: &str, limit: u64) -> laravel::Result<Vec<OutboxEvent>> {
    OutboxEvent::query()
        .filter(OutboxEvent::tenant_id.eq(scope.id()) & OutboxEvent::correlation_id.eq(correlation_id.to_owned()))
        .order_by(OutboxEvent::id.asc())
        .limit(limit)
        .get()
        .await
}

/// The id of the newest event in the tenant's outbox, or 0.
pub async fn latest_id(scope: TenantScope) -> laravel::Result<u64> {
    let newest = OutboxEvent::query()
        .filter(OutboxEvent::tenant_id.eq(scope.id()))
        .order_by(OutboxEvent::id.desc())
        .first()
        .await?;

    Ok(newest.map_or(0, |event| event.id))
}

/// The events of the tenant that were passed on to the subscriptions and happened from `from` up to
/// but not including `to`, the oldest first, as many as `limit`.
pub async fn published_between(
    scope: TenantScope,
    from: Timestamp,
    to: Timestamp,
    limit: u64,
) -> laravel::Result<Vec<OutboxEvent>> {
    OutboxEvent::query()
        .filter(
            OutboxEvent::tenant_id.eq(scope.id())
                & OutboxEvent::fanned_out_at.is_not_null()
                & OutboxEvent::occurred_at.ge(from)
                & OutboxEvent::occurred_at.lt(to),
        )
        .order_by(OutboxEvent::id.asc())
        .limit(limit)
        .get()
        .await
}

/// The tenant's events with these event ids. An id of another tenant, or of none, finds nothing.
pub async fn events_by_ids(scope: TenantScope, event_ids: &[String]) -> laravel::Result<Vec<OutboxEvent>> {
    if event_ids.is_empty() {
        return Ok(Vec::new());
    }

    OutboxEvent::query()
        .filter(OutboxEvent::tenant_id.eq(scope.id()) & OutboxEvent::event_id.is_in(event_ids.to_vec()))
        .order_by(OutboxEvent::id.asc())
        .get()
        .await
}

/// How the outbox stands: what waits, and what the relay did in a window. Only counts and times.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueState {
    /// When the oldest event that is neither published nor given up on happened.
    pub oldest_waiting_at: Option<Timestamp>,
    /// Events published since the window began.
    pub published: u64,
    /// Events the relay gave up on since the window began, but for those a person set aside.
    pub failed: u64,
    pub last_published_at: Option<Timestamp>,
}

/// Whether the platform's own webhook has an address. Without one the events wait in the outbox.
pub fn webhook_configured() -> bool {
    !laravel::config().section::<Webhook>().url.is_empty()
}

/// The state of the tenant's outbox, with the window beginning at `since`.
pub async fn queue_state(scope: TenantScope, since: Timestamp) -> laravel::Result<QueueState> {
    let mine = OutboxEvent::tenant_id.eq(scope.id());
    let oldest = OutboxEvent::query()
        .filter(mine.clone() & OutboxEvent::published_at.is_null() & OutboxEvent::failed_at.is_null())
        .order_by(OutboxEvent::id.asc())
        .first()
        .await?;
    let published = OutboxEvent::query()
        .filter(mine.clone() & OutboxEvent::published_at.ge(since))
        .count()
        .await?;
    let aside = discarded_ids(scope, OUTBOX).await?;
    let failed = OutboxEvent::query()
        .filter(
            mine.clone()
                & OutboxEvent::failed_at.ge(since)
                & OutboxEvent::published_at.is_null()
                & OutboxEvent::id.is_not_in(aside),
        )
        .count()
        .await?;
    let last = OutboxEvent::query()
        .filter(mine & OutboxEvent::published_at.is_not_null())
        .order_by(OutboxEvent::published_at.desc())
        .first()
        .await?;

    Ok(QueueState {
        oldest_waiting_at: oldest.map(|event| event.occurred_at),
        published,
        failed,
        last_published_at: last.and_then(|event| event.published_at),
    })
}
