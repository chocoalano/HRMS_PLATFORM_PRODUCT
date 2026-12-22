//! An employee's identity and pay numbers. Seeing them in full and changing them are both recorded,
//! by name and never by value.

use std::collections::HashMap;

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{EmployeeRepository, HistoryRepository, IdentityRepository};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Conflict, Employee, EmployeeEvent, EmployeeIdentity, EventName, FieldChange,
    HistorySource, Note, nik_taken,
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

/// What the tax of a person is figured from. No `Debug`: the numbers stay out of logs.
#[derive(Clone, Default)]
pub struct TaxProfile {
    pub ptkp_status: Option<String>,
    pub nik: Option<String>,
    pub npwp: Option<String>,
}

/// The employees whose record holds this NIK, still here or not.
pub async fn holders_of_nik(ports: &impl Ports, scope: TenantScope, nik: &str) -> laravel::Result<Vec<u64>> {
    ports.identities().holding_nik(scope, nik).await
}

/// The tax numbers of every employee that has any, by employee.
pub async fn tax_profiles(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, TaxProfile>> {
    Ok(ports
        .identities()
        .all(scope)
        .await?
        .into_iter()
        .map(|(id, identity)| {
            (
                id,
                TaxProfile {
                    ptkp_status: identity.ptkp_status,
                    nik: identity.nik,
                    npwp: identity.npwp,
                },
            )
        })
        .collect())
}

/// Sets the tax status of one employee and leaves the other numbers as they are. `false` when
/// there is no such employee, or a NIK already held by another conflicts.
pub async fn set_tax_status(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_id: u64,
    status: Option<&str>,
    today: Date,
) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    let Some(employee) = ports.employees().find(scope, employee_id).await? else {
        return Ok(false);
    };
    let held = ports
        .identities()
        .of_employee(scope, employee.id)
        .await?
        .unwrap_or_default();
    let identity = EmployeeIdentity {
        ptkp_status: status.map(str::to_owned),
        ..held
    };
    let note = Note {
        reason: "Status PTKP diatur dari pengaturan pajak".to_owned(),
        effective_date: today,
        source: HistorySource::Form,
    };

    Ok(update(ports, tenant, actor, &employee, identity, note).await?.is_ok())
}
