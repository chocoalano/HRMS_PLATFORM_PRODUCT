//! What payroll hands to the accounting system, as `integrations` takes it.

use serde_json::Value;

use crate::domains::integrations::{self, Delivery, Draft, deliver_events, manage_endpoint};
use crate::domains::payroll::application::ports::{Deliveries, Endpoint};
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct AccountingDeliveries;

impl Deliveries for AccountingDeliveries {
    async fn enqueue(
        &self,
        tenant: &Tenant,
        event: &str,
        key: &str,
        subject: &str,
        payload: Value,
    ) -> laravel::Result<bool> {
        let draft = Draft {
            event_name: event.to_owned(),
            idempotency_key: key.to_owned(),
            subject: subject.to_owned(),
            payload,
        };

        deliver_events::enqueue(&integrations::ports(), tenant, &draft).await
    }

    async fn of(&self, scope: TenantScope, key: &str) -> laravel::Result<Option<Delivery>> {
        deliver_events::delivery_of(&integrations::ports(), scope, key).await
    }

    async fn endpoint(&self, scope: TenantScope) -> laravel::Result<Endpoint> {
        Ok(match manage_endpoint::endpoint(&integrations::ports(), scope).await? {
            None => Endpoint::Missing,
            Some(endpoint) if endpoint.active => Endpoint::Active,
            Some(_) => Endpoint::Inactive,
        })
    }

    async fn cancel(&self, scope: TenantScope, key: &str) -> laravel::Result<bool> {
        deliver_events::cancel(&integrations::ports(), scope, key).await
    }
}
