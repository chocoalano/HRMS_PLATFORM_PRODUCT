//! Follows someone who left until everything is settled.

use laravel::db;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{AccessRepository, AssetRepository, OffboardingRepository};
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, Employee, OffboardingItem, OffboardingLine, access_gone, checklist,
};
use crate::domains::organization::manage_reporting;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The list for someone who left; `None` while they still work here.
pub async fn of_employee(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
) -> laravel::Result<Option<Vec<OffboardingLine>>> {
    if !employee.status.has_left() {
        return Ok(None);
    }
    let assets = ports.assets().of_employee(scope, employee.id).await?;
    let open = assets.iter().filter(|asset| asset.returned_on.is_none()).count();
    let access = ports.access().of_employees(scope, vec![employee.id]).await?;
    let gone = access_gone(employee.user_id, access.get(&employee.id).map(|row| row.status));
    let reports = manage_reporting::reports_of(ports.organization(), scope, employee.id).await?;
    let ticks = ports.offboarding().ticks(scope, employee.id).await?;

    Ok(Some(checklist(open, gone, reports, &ticks)))
}

/// Confirms one item. `false` when the person still works here.
pub async fn tick(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    item: OffboardingItem,
) -> laravel::Result<bool> {
    if !employee.status.has_left() {
        return Ok(false);
    }
    let scope = TenantScope::of(tenant);
    db::transaction(async |_| {
        if ports
            .offboarding()
            .tick(scope, employee.id, item, &actor.sub, &actor.name)
            .await?
        {
            let entry = entry(AuditAction::OffboardingTicked, employee, item);
            ports.journal().audit(tenant, Some(actor), entry).await?;
        }

        Ok(true)
    })
    .await
}

/// Takes a confirmation back. `false` when the person still works here.
pub async fn untick(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    item: OffboardingItem,
) -> laravel::Result<bool> {
    if !employee.status.has_left() {
        return Ok(false);
    }
    let scope = TenantScope::of(tenant);
    db::transaction(async |_| {
        if ports.offboarding().untick(scope, employee.id, item).await? {
            let entry = entry(AuditAction::OffboardingUnticked, employee, item);
            ports.journal().audit(tenant, Some(actor), entry).await?;
        }

        Ok(true)
    })
    .await
}

fn entry(action: AuditAction, employee: &Employee, item: OffboardingItem) -> AuditEntry {
    AuditEntry {
        action,
        subject: employee.employee_number.clone(),
        meta: json!({ "item": item }),
        before: None,
        after: None,
    }
}
