//! The audit trail of a tenant, in its own database.

use crate::domains::integrations::application::ports::Journal;
use crate::domains::integrations::domain::AuditEntry;
use crate::shared::audit;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub struct TenantJournal;

impl Journal for TenantJournal {
    async fn audit(&self, tenant: &Tenant, actor: Option<&User>, entry: AuditEntry) -> laravel::Result<()> {
        audit::record(tenant, actor, entry.action.as_str(), &entry.subject, entry.meta).await
    }
}
