//! Every tenant, from the central database.

use crate::domains::integrations::application::ports::Directory;
use crate::shared::tenancy::Tenant;

pub struct TenantDirectory;

impl Directory for TenantDirectory {
    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        Tenant::query().order_by(Tenant::id.asc()).get().await
    }

    async fn tenant(&self, public_id: &str) -> laravel::Result<Option<Tenant>> {
        Tenant::query()
            .filter(Tenant::sso_tenant_id.eq(public_id))
            .first()
            .await
    }
}
