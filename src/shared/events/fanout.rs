//! Passes each event of the outbox on to whoever a tenant subscribed. The shared code does not know
//! who they are: `Fanout` is served by a domain and registered by the application. It runs apart
//! from the platform's webhook, so that neither holds back the other.

use std::pin::Pin;

use laravel::model::update;

use super::{OutboxEvent, latest_id};
use crate::shared::tenancy::{Tenant, TenantScope};

/// Events passed on for one tenant in one run.
const BATCH: u64 = 100;

/// A future behind `dyn`, which `async fn` in a trait can't be.
pub type Fanned<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

pub trait Fanout: Send + Sync {
    /// Outbox rows up to the answer interest nobody; `None` when nobody is subscribed at all.
    fn wanted_after<'a>(&'a self, tenant: &'a Tenant) -> Fanned<'a, Option<u64>>;

    /// Makes what each subscriber is to be sent of one event. Called in the transaction that records
    /// that the event was passed on. How many were made.
    fn fan_out<'a>(&'a self, tenant: &'a Tenant, event: &'a OutboxEvent) -> Fanned<'a, u64>;
}

/// Passes on what waits in the tenant in scope, oldest first, each event in a transaction of its own
/// with what was made of it.
pub(super) async fn spread(tenant: &Tenant) -> laravel::Result<()> {
    let fanout = laravel::resolve::<dyn Fanout>().await?;
    let scope = TenantScope::of(tenant);
    let waiting = OutboxEvent::tenant_id.eq(scope.id()) & OutboxEvent::fanned_out_at.is_null();
    // The newest is read before who wants what: whoever subscribes meanwhile starts after it.
    let newest = latest_id(scope).await?;
    let wanted = fanout.wanted_after(tenant).await?;
    let unwanted = wanted.map_or(newest, |after| after.min(newest));
    let skipped = waiting.clone() & OutboxEvent::id.le(unwanted);
    update!(OutboxEvent::query().filter(skipped) { fanned_out_at: Some(laravel::now().timestamp()) }).await?;
    if wanted.is_none() {
        return Ok(());
    }

    let events = OutboxEvent::query()
        .filter(waiting)
        .order_by(OutboxEvent::id.asc())
        .limit(BATCH)
        .get()
        .await?;
    for event in events {
        laravel::db::transaction(async |_| {
            fanout.fan_out(tenant, &event).await?;
            update!(OutboxEvent::query().filter(OutboxEvent::id.eq(event.id)) {
                fanned_out_at: Some(laravel::now().timestamp()),
            })
            .await?;

            laravel::Result::Ok(())
        })
        .await?;
    }

    Ok(())
}
