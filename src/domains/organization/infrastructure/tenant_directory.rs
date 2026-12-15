//! Every tenant, from the central database.

use crate::domains::organization::application::ports::Directory;
use crate::shared::tenancy::Tenant;

pub struct TenantDirectory;

impl Directory for TenantDirectory {
    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        Tenant::query().order_by(Tenant::id.asc()).get().await
    }
}
