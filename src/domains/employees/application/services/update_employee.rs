use laravel::db;
use serde_json::json;

use super::{link_account as linking, manage_access};
use crate::domains::employees::application::ports::{Journal, NoShows, Ports};
use crate::domains::employees::domain::repositories::{
    EmployeeRepository, HistoryRepository, IdentityRepository, OffboardingRepository,
};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Conflict, Employee, EmployeeDetails, EmployeeEvent, EmployeeStatus, EventName,
    FieldChange, HistorySource, Note, conflicts, incoming_problem, movement_only, nik_taken,
};
use crate::domains::organization::{Ports as _, StructureRepository};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Saves what HR changed. A new email may link an account; leaving or a corrected email takes login
/// access away, recorded with the change and carried out once it has committed.
pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    mut employee: Employee,
    details: EmployeeDetails,
    note: Note,
) -> laravel::Result<Result<(), Conflict>> {
    let scope = TenantScope::of(tenant);
    if let Some(conflict) = conflicts(ports.employees(), scope, &details, Some(employee.id)).await? {
        return Ok(Err(conflict));
    }

    if let Some(conflict) = incoming_problem(Some(&employee), &details, tenancy::today()) {
        return Ok(Err(conflict));
    }

    if let Some(field) = movement_only(&employee, &details)
        && ports.keeps_structure(scope).await?
    {
        return Ok(Err(Conflict::MovementOnly(field)));
    }

    let before = employee.clone();
    let fields = details.changes(&employee);
    if fields.is_empty() {
        return Ok(Ok(()));
    }
    // The event is filed under the new number, so it names the old one too...
    let mut meta = json!({ "fields": fields });
    if fields.contains(&"employee_number") {
        meta["employee_number_before"] = json!(employee.employee_number);
    }
    let returning = before.status.has_left() && !details.status.has_left();
    let saved = db::transaction(async |_| {
        // Saves take turns, so two can't both find the same email free.
        if returning || fields.contains(&"email") {
            ports.organization().structure().lock(scope).await?;
            if let Some(conflict) = conflicts(ports.employees(), scope, &details, Some(employee.id)).await? {
                return Ok(Err(conflict));
            }
        }
        // Their NIK was free to give to someone else while they were gone.
        if returning {
            // The next time they leave starts a list of its own.
            ports.offboarding().clear(scope, employee.id).await?;
            let identity = ports.identities().of_employee(scope, employee.id).await?;
            if let Some(nik) = identity.and_then(|identity| identity.nik) {
                ports.identities().take_nik(scope, &nik).await?;
                if nik_taken(ports.employees(), ports.identities(), scope, &nik, employee.id).await? {
                    return Ok(Err(Conflict::Nik));
                }
            }
        }
        ports.employees().save(scope, &mut employee, &details).await?;
        if fields.contains(&"email") {
            linking::link_new(ports, tenant, &mut employee).await?;
        }
        let entry = AuditEntry {
            action: AuditAction::Updated,
            subject: employee.employee_number.clone(),
            meta,
            before: Some(before.snapshot()),
            after: Some(employee.snapshot()),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let changes = FieldChange::between(Some(&before.snapshot()), &employee.snapshot(), &fields);
        ports
            .history()
            .add(scope, employee.id, &changes, &note, Some(&actor.sub))
            .await?;
        let name = EventName::of_change(before.status, employee.status);
        let event = EmployeeEvent::new(name, &employee, fields);
        ports.journal().publish(tenant, Some(actor), event).await?;
        if before.status == EmployeeStatus::Incoming && employee.status.has_left() {
            ports.no_shows().never_started(tenant, Some(actor), employee.id).await?;
        }

        manage_access::follow(ports, tenant, &before, &employee, &actor.sub)
            .await
            .map(Ok)
    })
    .await;

    match saved {
        Ok(Ok(revocation)) => {
            manage_access::send(ports, revocation).await;

            Ok(Ok(()))
        }
        Ok(Err(conflict)) => Ok(Err(conflict)),
        Err(error) if db::is_unique_violation(&error) => Ok(Err(Conflict::Number)),
        Err(error) => Err(error),
    }
}

/// What a person keeps up to date on their own record.
pub async fn contact(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    mut employee: Employee,
    phone: Option<String>,
    address: Option<String>,
) -> laravel::Result<()> {
    let fields: Vec<&'static str> = [
        ("phone", employee.phone != phone),
        ("address", employee.address != address),
    ]
    .into_iter()
    .filter_map(|(name, changed)| changed.then_some(name))
    .collect();
    if fields.is_empty() {
        return Ok(());
    }

    let scope = TenantScope::of(tenant);
    let before = employee.snapshot();
    db::transaction(async |_| {
        ports
            .employees()
            .save_contact(scope, &mut employee, phone, address)
            .await?;

        let entry = AuditEntry {
            action: AuditAction::ProfileUpdated,
            subject: employee.employee_number.clone(),
            meta: json!({ "fields": fields }),
            before: Some(before.clone()),
            after: Some(employee.snapshot()),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let note = Note {
            reason: "Diperbarui sendiri".to_owned(),
            effective_date: tenancy::today(),
            source: HistorySource::Profile,
        };
        let changes = FieldChange::between(Some(&before), &employee.snapshot(), &fields);
        ports
            .history()
            .add(scope, employee.id, &changes, &note, Some(&actor.sub))
            .await?;
        let event = EmployeeEvent::new(EventName::Updated, &employee, fields);
        ports.journal().publish(tenant, Some(actor), event).await
    })
    .await
}
