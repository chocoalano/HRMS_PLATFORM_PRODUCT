//! The journal of a tenant: its audit trail and its outbox, both in its own database.

use serde_json::Value;

use crate::domains::reimbursement::application::ports::Journal;
use crate::domains::reimbursement::domain::AuditEntry;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;
use crate::shared::{audit, events};

pub struct TenantJournal;

impl Journal for TenantJournal {
    async fn audit(&self, tenant: &Tenant, actor: Option<&User>, entry: AuditEntry) -> laravel::Result<()> {
        audit::record(tenant, actor, entry.action.as_str(), &entry.subject, entry.meta).await
    }

    async fn publish(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> laravel::Result<()> {
        events::publish(tenant, actor, name, subject, payload).await
    }
}
