//! The journal of a tenant: its audit trail and its outbox, both in its own database.

use serde_json::json;

use crate::domains::employees::application::ports::Journal;
use crate::domains::employees::domain::{AuditEntry, EmployeeEvent, Snapshot};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;
use crate::shared::{audit, events};

pub struct TenantJournal;

impl Journal for TenantJournal {
    async fn audit(&self, tenant: &Tenant, actor: Option<&User>, entry: AuditEntry) -> laravel::Result<()> {
        audit::record_change(
            tenant,
            actor,
            entry.action.as_str(),
            &entry.subject,
            entry.meta,
            entry.before.as_ref().map(Snapshot::value),
            entry.after.as_ref().map(Snapshot::value),
        )
        .await
    }

    async fn publish(&self, tenant: &Tenant, actor: Option<&User>, event: EmployeeEvent) -> laravel::Result<()> {
        let payload = match event.movement {
            Some(facts) => json!({
                "employee_id": event.employee_id,
                "employee_number": event.employee_number,
                "movement": facts.movement,
                "effective_date": facts.effective_date.to_string(),
                "prorate": facts.prorate,
                "affects_salary": facts.affects_salary,
                "cancelled": facts.cancelled,
            }),
            None => json!({
                "employee_id": event.employee_id,
                "employee_number": event.employee_number,
                "fields": event.fields,
            }),
        };

        events::publish(tenant, actor, event.name.as_str(), &event.employee_number, payload).await
    }
}
