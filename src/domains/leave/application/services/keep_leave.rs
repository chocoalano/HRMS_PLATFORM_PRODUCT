//! What HR keeps: the types of leave and everyone's balances.

use std::collections::HashMap;

use laravel::time::civil::date;
use serde_json::json;

use crate::domains::leave::application::commands::Granting;
use crate::domains::leave::application::ports::{Journal, Ports};
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{
    Accrual, AuditAction, AuditEntry, Days, EntryKind, LeaveRefusal, LeaveType, LedgerEntry, TypeDetails,
    default_types, ineligibility,
};
use crate::domains::organization::{People as _, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Kept<T> = laravel::Result<Result<T, LeaveRefusal>>;

pub async fn types(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<LeaveType>> {
    ports.leave().types(scope).await
}

pub async fn save_type(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    mut details: TypeDetails,
    from_next: bool,
) -> Kept<()> {
    let scope = TenantScope::of(tenant);
    laravel::db::transaction(async |_| {
        // Two saves at once would both find the name free.
        ports.leave().lock(scope, 0).await?;
        let all = ports.leave().types(scope).await?;
        if id.is_some_and(|id| !all.iter().any(|one| one.id == id && !one.archived)) {
            return Ok(Err(LeaveRefusal::UnknownType));
        }
        let name = details.name.to_lowercase();
        if all
            .iter()
            .any(|one| !one.archived && Some(one.id) != id && one.details.name.to_lowercase() == name)
        {
            return Ok(Err(LeaveRefusal::NameTaken));
        }
        let before = all.iter().find(|one| Some(one.id) == id).map(|one| &one.details);
        date_terms(&mut details, before, from_next)?;
        let id = match id {
            Some(id) => {
                ports.leave().update_type(scope, id, &details).await?;
                id
            }
            None => ports.leave().add_type(scope, &details).await?.id,
        };
        let entry = AuditEntry {
            action: AuditAction::TypeSaved,
            subject: format!("leave_type:{id}"),
            meta: json!({
                "name": details.name,
                "paid": details.paid,
                "has_balance": details.has_balance,
                "half_day": details.half_day,
                "max_days": details.max_days,
                "default_days": details.default_days,
                "accrual": details.accrual,
                "carry_max": details.carry_max,
                "carry_expiry_month": details.carry_expiry_month,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Says from when the calendar's terms hold: kept while they stay, set afresh when they change.
fn date_terms(details: &mut TypeDetails, before: Option<&TypeDetails>, from_next: bool) -> laravel::Result<()> {
    let on = tenancy::today();
    if !details.has_balance {
        details.accrual = Accrual::Manual;
        details.carry_max = None;
        details.carry_expiry_month = None;
    }
    details.accrues_from = match before.filter(|one| one.accrual == details.accrual) {
        _ if details.accrual == Accrual::Manual => None,
        Some(one) => one.accrues_from,
        None if !from_next => Some(on),
        None if details.accrual == Accrual::Yearly => Some(date(on.year() + 1, 1, 1)),
        None => Some(on.last_of_month().tomorrow()?),
    };
    let holds = details.carry_max.is_some() || details.carry_expiry_month.is_some();
    // Terms that changed start over today, so that the year already running keeps its balances.
    let kept = before
        .filter(|one| (one.carry_max, one.carry_expiry_month) == (details.carry_max, details.carry_expiry_month))
        .and_then(|one| one.carry_since);
    details.carry_since = holds.then(|| kept.unwrap_or(on));

    Ok(())
}

pub async fn archive_type(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Kept<()> {
    let scope = TenantScope::of(tenant);
    if !ports.leave().types(scope).await?.iter().any(|one| one.id == id) {
        return Ok(Err(LeaveRefusal::UnknownType));
    }

    laravel::db::transaction(async |_| {
        ports.leave().archive_type(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::TypeArchived,
            subject: format!("leave_type:{id}"),
            meta: json!({}),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Adds the starting set where the tenant has no type yet.
pub async fn use_defaults(ports: &impl Ports, tenant: &Tenant, actor: &User) -> laravel::Result<u32> {
    if !ports.leave().types(TenantScope::of(tenant)).await?.is_empty() {
        return Ok(0);
    }
    let mut added = 0;
    for details in default_types() {
        if save_type(ports, tenant, actor, None, details, false).await?.is_ok() {
            added += 1;
        }
    }

    Ok(added)
}

/// How many were given days and how many were passed over for not being eligible.
#[derive(Debug, PartialEq, Eq)]
pub struct Granted {
    pub given: u32,
    pub passed_over: u32,
}

pub async fn grant(ports: &impl Ports, tenant: &Tenant, actor: &User, asked: Granting) -> Kept<Granted> {
    let scope = TenantScope::of(tenant);
    let types = ports.leave().types(scope).await?;
    let Some(kind) = types
        .into_iter()
        .find(|one| one.id == asked.leave_type_id && !one.archived)
    else {
        return Ok(Err(LeaveRefusal::UnknownType));
    };
    if !kind.details.has_balance {
        return Ok(Err(LeaveRefusal::NoBalance));
    }
    let note = asked.note.as_deref().map(str::trim).filter(|note| !note.is_empty());
    if asked.days == Days::default() {
        return Ok(Err(LeaveRefusal::NothingToGrant));
    }
    if asked.days < Days::default() && note.is_none() {
        return Ok(Err(LeaveRefusal::NoteRequired));
    }
    let people: HashMap<u64, _> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| person.here() && branch_access::sees(person.id))
        .map(|person| (person.id, person))
        .collect();
    let mut ids = asked.employee_ids.clone();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.iter().any(|id| !people.contains_key(id)) {
        return Ok(Err(LeaveRefusal::UnknownEmployee));
    }
    let today = tenancy::today();
    // Days taken away are a correction, so eligibility does not stand in the way.
    let eligible: Vec<u64> = ids
        .iter()
        .copied()
        .filter(|id| {
            let person = &people[id];
            asked.days < Days::default()
                || ineligibility(&kind, person.joined_on, person.employment_type.as_deref(), today).is_none()
        })
        .collect();
    let entry_kind = if asked.days > Days::default() {
        EntryKind::Grant
    } else {
        EntryKind::Adjustment
    };

    laravel::db::transaction(async |_| {
        for &employee_id in &eligible {
            let entry = LedgerEntry {
                employee_id,
                leave_type_id: kind.id,
                kind: entry_kind,
                days: asked.days,
                effective_on: today,
                period: None,
                request_id: None,
                note: note.map(str::to_owned),
                recorded_by_sub: actor.sub.clone(),
            };
            ports.leave().record(scope, &entry).await?;
        }
        let audit = AuditEntry {
            action: AuditAction::Granted,
            subject: format!("leave_type:{}", kind.id),
            meta: json!({ "days": asked.days, "employee_ids": eligible, "note": note }),
        };
        ports.journal().audit(tenant, Some(actor), audit).await?;

        Ok(Ok(Granted {
            given: u32::try_from(eligible.len()).unwrap_or(u32::MAX),
            passed_over: u32::try_from(ids.len() - eligible.len()).unwrap_or(u32::MAX),
        }))
    })
    .await
}
