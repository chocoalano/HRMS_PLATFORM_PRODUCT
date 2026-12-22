//! The journal of a tenant: its audit trail and its outbox, both in its own database.

use serde_json::Value;

use crate::domains::analytics::application::ports::Journal;
use crate::domains::analytics::domain::AuditEntry;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;
use crate::shared::{audit, events};

pub struct TenantJournal;

impl Journal for TenantJournal {
    async fn audit(&self, tenant: &Tenant, actor: &User, entry: AuditEntry) -> laravel::Result<()> {
        audit::record(tenant, Some(actor), entry.action.as_str(), &entry.subject, entry.meta).await
    }

    async fn publish(
        &self,
        tenant: &Tenant,
        actor: &User,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> laravel::Result<()> {
        events::publish(tenant, Some(actor), name, subject, payload).await
    }
}
