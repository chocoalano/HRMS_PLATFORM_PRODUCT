//! Who manages integrations over the whole company, as the permission tables say.

use crate::domains::integrations::application::ports::Operators;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;

pub struct WebhookOperators;

impl Operators for WebhookOperators {
    async fn may_manage(&self, tenant: &Tenant, user: &User) -> laravel::Result<bool> {
        let holders = access::holders(tenant, permission::INTEGRATIONS_MANAGE).await?;

        Ok(holders.iter().any(|holder| holder.id == user.id))
    }
}
