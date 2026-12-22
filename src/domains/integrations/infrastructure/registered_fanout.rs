//! The webhook subscriptions as the outbox's relay sees them: `shared/events::Fanout`, registered by
//! the application, since shared code knows no domain.

use crate::domains::integrations::application::services::deliver_webhooks;
use crate::domains::integrations::webhook_ports;
use crate::shared::events::{Fanned, Fanout, OutboxEvent};
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct WebhookFanout;

impl Fanout for WebhookFanout {
    fn wanted_after<'a>(&'a self, tenant: &'a Tenant) -> Fanned<'a, Option<u64>> {
        Box::pin(async move { deliver_webhooks::wanted_after(&webhook_ports(), TenantScope::of(tenant)).await })
    }

    fn fan_out<'a>(&'a self, tenant: &'a Tenant, event: &'a OutboxEvent) -> Fanned<'a, u64> {
        Box::pin(async move { deliver_webhooks::fan_out(&webhook_ports(), tenant, event).await })
    }
}
