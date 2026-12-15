//! An employee's documents, sealed on the private disk.

use crate::domains::employees::application::ports::Files;
use crate::shared::files::vault;
use crate::shared::tenancy::Tenant;

pub struct EncryptedDisk;

impl Files for EncryptedDisk {
    async fn put(&self, tenant: &Tenant, contents: &[u8]) -> laravel::Result<String> {
        vault::put(&format!("tenants/{}/documents", tenant.sso_tenant_id), contents).await
    }

    async fn get(&self, path: &str) -> laravel::Result<Vec<u8>> {
        vault::get(path).await
    }

    async fn remove(&self, path: &str) -> laravel::Result<()> {
        vault::delete(path).await
    }
}
