use laravel::db;
use serde_json::json;

use super::{link_account as linking, manage_access};
use crate::domains::employees::application::ports::{Journal, NoShows, Ports};
use crate::domains::employees::domain::repositories::{
    AssetRepository, EmployeeRepository, EmploymentRepository, HistoryRepository,
};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, DeletionRefusal, Employee, EmployeeEvent, EmployeeStatus, EventName, FieldChange,
    HistorySource, Note,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Removes an employee from the lists. The record lets go of its account, so the account can be
/// linked to another, and whatever login access it had is taken away.
pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    mut employee: Employee,
    reason: String,
) -> laravel::Result<Result<(), DeletionRefusal>> {
    let scope = TenantScope::of(tenant);
    let held = ports.assets().of_employee(scope, employee.id).await?;
    if held.iter().any(|asset| asset.returned_on.is_none()) {
        return Ok(Err(DeletionRefusal::HoldsAssets));
    }
    let waiting = ports.employments().pending(scope).await?;
    if waiting.iter().any(|change| change.employee_id == employee.id) {
        return Ok(Err(DeletionRefusal::ChangeWaiting));
    }
    let before = employee.clone();
    let sub = linking::account_of(ports, &employee).await?.map(|account| account.sub);

    let mut meta = json!({ "employee_number": employee.employee_number });
    if let Some(user_id) = employee.user_id {
        meta["user_id"] = json!(user_id);
    }
    let revocation = db::transaction(async |_| {
        ports.employees().delete(scope, &mut employee).await?;

        let entry = AuditEntry {
            action: AuditAction::Deleted,
            subject: employee.employee_number.clone(),
            meta: meta.clone(),
            before: Some(before.snapshot()),
            after: None,
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let note = Note {
            reason: reason.clone(),
            effective_date: tenancy::today(),
            source: HistorySource::Form,
        };
        let changes = [FieldChange::named("deleted")];
        ports
            .history()
            .add(scope, employee.id, &changes, &note, Some(&actor.sub))
            .await?;
        // Someone who had left already was told as gone when that was recorded. Someone who never
        // started was never employed, so only the record changed.
        if !before.status.has_left() {
            let event = if before.status == EmployeeStatus::Incoming {
                EmployeeEvent::new(EventName::Updated, &employee, vec!["deleted"])
            } else {
                EmployeeEvent::new(EventName::Terminated, &employee, Vec::new())
            };
            ports.journal().publish(tenant, Some(actor), event).await?;
        }
        if before.status == EmployeeStatus::Incoming {
            ports.no_shows().never_started(tenant, Some(actor), before.id).await?;
        }

        manage_access::take_away(ports, tenant, &before, sub.clone(), &actor.sub).await
    })
    .await?;
    manage_access::send(ports, revocation).await;

    Ok(Ok(()))
}
