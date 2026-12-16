//! The audit trail of a tenant, in its own database.

use crate::domains::statutory::application::ports::Journal;
use crate::domains::statutory::domain::AuditEntry;
use crate::shared::audit;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub struct TenantJournal;

impl Journal for TenantJournal {
    async fn audit(&self, tenant: &Tenant, actor: &User, entry: AuditEntry) -> laravel::Result<()> {
        audit::record(tenant, Some(actor), entry.action.as_str(), &entry.subject, entry.meta).await
    }
}
