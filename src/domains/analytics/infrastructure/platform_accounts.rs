//! The tenants and the people the platform knows, for work that starts from names alone.

use crate::domains::analytics::application::ports::Accounts;
use crate::shared::auth::{User, access};
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct PlatformAccounts;

impl Accounts for PlatformAccounts {
    async fn tenant(&self, public_id: &str) -> laravel::Result<Tenant> {
        Tenant::query()
            .filter(Tenant::sso_tenant_id.eq(public_id))
            .first_or_fail()
            .await
    }

    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        Tenant::query().order_by(Tenant::id.asc()).get().await
    }

    async fn user(&self, sub: &str) -> laravel::Result<Option<User>> {
        User::first_where(User::sub.eq(sub)).await
    }

    async fn shut_out(&self, tenant: &Tenant, sub: &str) -> laravel::Result<bool> {
        let Some(user) = User::first_where(User::sub.eq(sub)).await? else {
            return Ok(true);
        };

        Ok(!access::shut_out(TenantScope::of(tenant), vec![user.id])
            .await?
            .is_empty())
    }
}
