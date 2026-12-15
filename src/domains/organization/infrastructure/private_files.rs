//! What is attached to announcements, sealed on the private disk in the tenant's own folder.

use crate::domains::organization::application::ports::Files;
use crate::shared::files::vault;
use crate::shared::tenancy::Tenant;

pub struct SealedFiles;

impl Files for SealedFiles {
    async fn keep(&self, tenant: &Tenant, contents: &[u8]) -> laravel::Result<String> {
        vault::put(&format!("tenants/{}/announcements", tenant.sso_tenant_id), contents).await
    }

    async fn read(&self, path: &str) -> laravel::Result<Vec<u8>> {
        vault::get(path).await
    }

    async fn remove(&self, path: &str) -> laravel::Result<()> {
        vault::delete(path).await
    }
}
