//! The file a run makes, sealed on the private disk in the tenant's own folder.

use crate::domains::analytics::application::ports::Outputs;
use crate::shared::files::vault;
use crate::shared::tenancy::Tenant;

pub struct SealedOutputs;

impl Outputs for SealedOutputs {
    async fn keep(&self, tenant: &Tenant, contents: &[u8]) -> laravel::Result<String> {
        vault::put(&format!("tenants/{}/analytics-runs", tenant.sso_tenant_id), contents).await
    }

    async fn remove(&self, path: &str) -> laravel::Result<()> {
        vault::delete(path).await
    }

    async fn read(&self, path: &str) -> laravel::Result<Vec<u8>> {
        vault::get(path).await
    }
}
