//! The outbox as the reconciliation reads it: through the public functions of `shared/events`.

use crate::domains::integrations::application::ports::PublishedEvents;
use crate::domains::integrations::domain::Window;
use crate::shared::events::{self, OutboxEvent};
use crate::shared::tenancy::TenantScope;

pub struct OutboxEvents;

impl PublishedEvents for OutboxEvents {
    async fn between(&self, scope: TenantScope, window: &Window, limit: u64) -> laravel::Result<Vec<OutboxEvent>> {
        events::published_between(scope, window.from, window.to, limit).await
    }

    async fn by_ids(&self, scope: TenantScope, event_ids: &[String]) -> laravel::Result<Vec<OutboxEvent>> {
        events::events_by_ids(scope, event_ids).await
    }
}
