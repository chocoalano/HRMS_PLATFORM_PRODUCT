//! Attendance's pictures and papers, sealed on the private disk in the tenant's own folders.

use crate::domains::attendance::application::ports::PrivateFiles;
use crate::shared::files::vault;
use crate::shared::tenancy::Tenant;

pub struct SealedFiles;

impl PrivateFiles for SealedFiles {
    async fn keep(&self, tenant: &Tenant, kind: &str, contents: &[u8]) -> laravel::Result<String> {
        vault::put(&format!("tenants/{}/{kind}", tenant.sso_tenant_id), contents).await
    }

    async fn read(&self, path: &str) -> laravel::Result<Vec<u8>> {
        vault::get(path).await
    }

    async fn remove(&self, path: &str) -> laravel::Result<()> {
        vault::delete(path).await
    }
}
