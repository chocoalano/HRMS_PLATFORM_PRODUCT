//! Hands the company's things to employees and takes them back.

use std::collections::HashMap;

use laravel::db;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::{AssetRepository, EmployeeRepository};
use crate::domains::employees::domain::{
    Asset, AssetDetails, AssetRefusal, AssetStatus, AuditAction, AuditEntry, CompanyAsset, Employee, Handover, Return,
};
use crate::shared::auth::User;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

/// What came of taking something back.
#[derive(Debug, PartialEq, Eq)]
pub enum TakingBack {
    Done,
    /// Not one of the employee's, or already returned.
    NotHeld,
    BeforeHandover,
}

/// What the employee was given, the latest first, each with its inventory code.
pub async fn of_employee(ports: &impl Ports, scope: TenantScope, employee: &Employee) -> laravel::Result<Vec<Asset>> {
    let mut assets = ports.assets().of_employee(scope, employee.id).await?;
    if assets.is_empty() {
        return Ok(assets);
    }
    let codes: HashMap<u64, String> = ports
        .assets()
        .inventory(scope)
        .await?
        .into_iter()
        .map(|item| (item.id, item.code))
        .collect();
    for asset in &mut assets {
        asset.handover.code = asset.company_asset_id.and_then(|item| codes.get(&item).cloned());
    }

    Ok(assets)
}

/// The things of the inventory that can be handed over now.
pub async fn available(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<CompanyAsset>> {
    let mut items = ports.assets().inventory(scope).await?;
    items.retain(|item| item.status == AssetStatus::Available);

    Ok(items)
}

/// The inventory, by code, with who holds each thing that is out.
pub async fn inventory(
    ports: &impl Ports,
    scope: TenantScope,
) -> laravel::Result<Vec<(CompanyAsset, Option<Employee>)>> {
    let mut holders: HashMap<u64, u64> = HashMap::new();
    for (employee_id, asset) in ports.assets().unreturned(scope).await? {
        if let Some(item) = asset.company_asset_id {
            holders.insert(item, employee_id);
        }
    }
    let people: HashMap<u64, Employee> = ports
        .employees()
        .by_ids(scope, holders.values().copied().collect())
        .await?
        .into_iter()
        .map(|employee| (employee.id, employee))
        .collect();

    Ok(ports
        .assets()
        .inventory(scope)
        .await?
        .into_iter()
        .filter(|item| holders.get(&item.id).is_none_or(|id| branch_access::sees(*id)))
        .map(|item| {
            let holder = holders.get(&item.id).and_then(|employee| people.get(employee).cloned());

            (item, holder)
        })
        .collect())
}

/// Adds a thing to the inventory, under a new code when none is given.
pub async fn register(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    code: Option<String>,
    details: AssetDetails,
) -> laravel::Result<Result<(), AssetRefusal>> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.assets().take_inventory(scope).await?;
        let kept = ports.assets().inventory(scope).await?;
        if code.as_deref().is_some_and(|code| by_code(&kept, code).is_some()) {
            return Ok(Err(AssetRefusal::CodeTaken));
        }
        if details
            .serial
            .as_deref()
            .is_some_and(|serial| by_serial(&kept, serial).is_some())
        {
            return Ok(Err(AssetRefusal::SerialTaken));
        }
        add(ports, tenant, actor, &kept, code.clone(), &details).await?;

        Ok(Ok(()))
    })
    .await
}

/// What came of changing a thing of the inventory.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Done,
    NotFound,
    SerialTaken,
    /// What someone holds changes state only by coming back.
    Held,
}

/// Changes what a thing is, or where it stands while nobody holds it.
pub async fn change(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    details: AssetDetails,
    status: AssetStatus,
) -> laravel::Result<Change> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.assets().take_inventory(scope).await?;
        let kept = ports.assets().inventory(scope).await?;
        let Some(item) = kept.iter().find(|item| item.id == id) else {
            return Ok(Change::NotFound);
        };
        if (item.status == AssetStatus::Assigned) != (status == AssetStatus::Assigned) {
            return Ok(Change::Held);
        }
        let another = details.serial.as_deref().and_then(|serial| by_serial(&kept, serial));
        if another.is_some_and(|other| other.id != id) {
            return Ok(Change::SerialTaken);
        }
        ports.assets().update_item(scope, id, &details, status).await?;
        let entry = AuditEntry {
            action: AuditAction::AssetUpdated,
            subject: item.code.clone(),
            meta: json!({ "asset": id, "status": status }),
            before: None,
            after: None,
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Change::Done)
    })
    .await
}

/// Keeps the handover of a thing of the inventory, adding it first when the inventory has neither
/// its code nor its serial number.
pub async fn hand_over(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    handover: Handover,
) -> laravel::Result<Result<(), AssetRefusal>> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        // Two handovers of one thing at once would both find it free.
        ports.assets().take_inventory(scope).await?;
        let kept = ports.assets().inventory(scope).await?;
        let named = handover.code.as_deref().and_then(|code| by_code(&kept, code));
        let item = match (named, handover.serial.as_deref()) {
            (Some(item), _) if item.status == AssetStatus::Available => item.clone(),
            (Some(_), _) => return Ok(Err(AssetRefusal::CodeUnavailable)),
            (None, serial) => match serial.and_then(|serial| by_serial(&kept, serial)) {
                Some(item) if handover.code.is_some() => {
                    return Ok(Err(match item.status {
                        AssetStatus::Available => AssetRefusal::SerialTaken,
                        _ => AssetRefusal::SerialUnavailable,
                    }));
                }
                Some(item) if item.status == AssetStatus::Available => item.clone(),
                Some(_) => return Ok(Err(AssetRefusal::SerialUnavailable)),
                None => {
                    let details = AssetDetails {
                        kind: handover.kind,
                        name: handover.name.clone(),
                        serial: handover.serial.clone(),
                    };
                    let code = handover.code.clone();
                    add(ports, tenant, actor, &kept, code, &details).await?
                }
            },
        };
        ports.assets().set_status(scope, item.id, AssetStatus::Assigned).await?;
        let asset = ports
            .assets()
            .add(scope, employee.id, &item, &handover, &actor.sub)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::AssetHandedOver,
            subject: employee.employee_number.clone(),
            meta: json!({ "asset": asset.id, "code": item.code, "kind": item.details.kind }),
            before: None,
            after: None,
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

fn by_code<'a>(kept: &'a [CompanyAsset], code: &str) -> Option<&'a CompanyAsset> {
    kept.iter().find(|item| item.code.eq_ignore_ascii_case(code))
}

fn by_serial<'a>(kept: &'a [CompanyAsset], serial: &str) -> Option<&'a CompanyAsset> {
    let serial = serial.to_lowercase();

    kept.iter().find(|item| {
        item.details
            .serial
            .as_ref()
            .is_some_and(|own| own.to_lowercase() == serial)
    })
}

/// Writes a new thing and its audit entry. Call it inside a transaction that holds the inventory.
async fn add(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    kept: &[CompanyAsset],
    code: Option<String>,
    details: &AssetDetails,
) -> laravel::Result<CompanyAsset> {
    let code = code.unwrap_or_else(|| {
        let mut number = kept.len() + 1;
        while by_code(kept, &format!("AST-{number:04}")).is_some() {
            number += 1;
        }

        format!("AST-{number:04}")
    });
    let item = ports
        .assets()
        .register(TenantScope::of(tenant), &code, details, AssetStatus::Available)
        .await?;
    let entry = AuditEntry {
        action: AuditAction::AssetRegistered,
        subject: item.code.clone(),
        meta: json!({ "asset": item.id, "kind": details.kind }),
        before: None,
        after: None,
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(item)
}

pub async fn take_back(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee: &Employee,
    asset_id: u64,
    returned: Return,
) -> laravel::Result<TakingBack> {
    let scope = TenantScope::of(tenant);
    let assets = ports.assets().of_employee(scope, employee.id).await?;
    let Some(asset) = assets
        .into_iter()
        .find(|asset| asset.id == asset_id && asset.returned_on.is_none())
    else {
        return Ok(TakingBack::NotHeld);
    };
    if returned.on < asset.handover.handed_over_on {
        return Ok(TakingBack::BeforeHandover);
    }

    db::transaction(async |_| {
        if !ports
            .assets()
            .take_back(scope, asset.id, returned.on, returned.condition.as_deref())
            .await?
        {
            return Ok(TakingBack::NotHeld);
        }
        if let Some(item) = asset.company_asset_id {
            ports.assets().set_status(scope, item, returned.state).await?;
        }
        let entry = AuditEntry {
            action: AuditAction::AssetReturned,
            subject: employee.employee_number.clone(),
            meta: json!({ "asset": asset.id, "kind": asset.handover.kind, "state": returned.state }),
            before: None,
            after: None,
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(TakingBack::Done)
    })
    .await
}
