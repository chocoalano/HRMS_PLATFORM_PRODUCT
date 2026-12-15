//! Keeping the shift templates.

use laravel::db;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, Ports};
use crate::domains::attendance::domain::repositories::{RosterRepository, SiteRepository};
use crate::domains::attendance::domain::{AuditAction, AuditEntry, Shift, ShiftDetails, ShiftRefusal, clock_of};
use crate::domains::organization::same_name;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), ShiftRefusal>>;

/// The shifts in use.
pub async fn list(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Shift>> {
    let mut shifts = ports.rosters().shifts(scope).await?;
    shifts.retain(|shift| !shift.archived);

    Ok(shifts)
}

/// Adds a shift, or with an id changes the one in use. Days already rostered keep their hours.
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    details: ShiftDetails,
) -> Outcome {
    let scope = TenantScope::of(tenant);
    if details.hours.start_minute == details.hours.end_minute {
        return Ok(Err(ShiftRefusal::BadHours));
    }

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let shifts = list(ports, scope).await?;
        if let Some(id) = id
            && !shifts.iter().any(|shift| shift.id == id)
        {
            return Ok(Err(ShiftRefusal::NotFound));
        }
        if shifts
            .iter()
            .any(|shift| Some(shift.id) != id && same_name(&shift.details.code, &details.code))
        {
            return Ok(Err(ShiftRefusal::CodeTaken));
        }
        let id = match id {
            Some(id) => {
                ports.rosters().update_shift(scope, id, &details).await?;
                id
            }
            None => ports.rosters().add_shift(scope, &details).await?.id,
        };
        let entry = AuditEntry {
            action: AuditAction::ShiftSaved,
            subject: format!("shift:{id}"),
            meta: json!({
                "code": details.code,
                "starts": clock_of(details.hours.start_minute),
                "ends": clock_of(details.hours.end_minute),
                "tolerance": details.hours.tolerance_minutes,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Takes a shift out of use. Days already rostered with it stay.
pub async fn archive(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        if !list(ports, scope).await?.iter().any(|shift| shift.id == id) {
            return Ok(Err(ShiftRefusal::NotFound));
        }
        ports.rosters().archive_shift(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::ShiftArchived,
            subject: format!("shift:{id}"),
            meta: json!({}),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}
