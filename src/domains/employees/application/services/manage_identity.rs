//! An employee's identity and pay numbers. Seeing them in full and changing them are both recorded,
//! by name and never by value.

use laravel::db;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{HistoryRepository, IdentityRepository};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Conflict, Employee, EmployeeEvent, EmployeeIdentity, EventName, FieldChange, Note,
    nik_taken,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The numbers as anyone who may see the employee reads them, or `None` when none were written.
pub async fn masked(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
) -> laravel::Result<Option<EmployeeIdentity>> {
    let identity = ports.identities().of_employee(scope, employee.id).await?;

    Ok(identity.map(|identity| identity.masked()))
}

/// The numbers in full, for someone granted to see them. The view is on the record before they are
/// handed over.
pub async fn view(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
) -> laravel::Result<EmployeeIdentity> {
    let identity = ports
        .identities()
        .of_employee(TenantScope::of(tenant), employee.id)
        .await?;
    let entry = AuditEntry {
        action: AuditAction::IdentityViewed,
        subject: employee.employee_number.clone(),
        meta: json!({}),
        before: None,
        after: None,
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(identity.unwrap_or_default())
}

/// Replaces the numbers. A NIK belongs to one employee who has not left.
pub async fn update(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    identity: EmployeeIdentity,
    note: Note,
) -> laravel::Result<Result<(), Conflict>> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if let Some(nik) = &identity.nik {
            ports.identities().take_nik(scope, nik).await?;
            if !employee.status.has_left()
                && nik_taken(ports.employees(), ports.identities(), scope, nik, employee.id).await?
            {
                return Ok(Err(Conflict::Nik));
            }
        }
        let before = ports.identities().of_employee(scope, employee.id).await?;
        let fields = identity.changes(&before.clone().unwrap_or_default());
        if fields.is_empty() {
            return Ok(Ok(()));
        }

        ports.identities().save(scope, employee.id, &identity).await?;
        let entry = AuditEntry {
            action: AuditAction::IdentityUpdated,
            subject: employee.employee_number.clone(),
            meta: json!({ "fields": fields }),
            before: before.as_ref().map(EmployeeIdentity::snapshot),
            after: Some(identity.snapshot()),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        // The history says which numbers changed, never what they are.
        let changes: Vec<FieldChange> = fields.iter().map(|field| FieldChange::named(field)).collect();
        ports
            .history()
            .add(scope, employee.id, &changes, &note, Some(&actor.sub))
            .await?;
        let event = EmployeeEvent::new(EventName::Updated, employee, fields);
        ports.journal().publish(tenant, Some(actor), event).await?;

        Ok(Ok(()))
    })
    .await
}
