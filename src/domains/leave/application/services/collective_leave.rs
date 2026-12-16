//! A day the whole company takes off. Those who keep working are named; everyone else is expected
//! by nobody, and those who have the chosen kind of leave give a day of it.

use serde_json::json;

use crate::domains::attendance::DayKind;
use crate::domains::leave::application::commands::Declaring;
use crate::domains::leave::application::ports::{Calendar, Journal, Ports};
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{
    AuditAction, AuditEntry, BACKDATE_DAYS, CollectiveDay, Days, EntryKind, LeaveRefusal, LeaveStatus, LeaveType,
    LedgerEntry, ineligibility,
};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, LeaveRefusal>>;

/// Every collective day from a month ago on, the earliest first.
pub async fn recent(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<CollectiveDay>> {
    let from = tenancy::today().checked_sub(laravel::time::ToSpan::days(BACKDATE_DAYS))?;
    let to = tenancy::today().checked_add(laravel::time::ToSpan::days(366_i64))?;

    ports.leave().collective_days(scope, from, to).await
}

/// Returns how many people gave a day of leave for it.
pub async fn declare(ports: &impl Ports, tenant: &Tenant, actor: &User, asked: Declaring) -> Done<u32> {
    let scope = TenantScope::of(tenant);
    let kind = match asked.leave_type_id {
        Some(id) => {
            let types = ports.leave().types(scope).await?;
            let Some(kind) = types.into_iter().find(|one| one.id == id && !one.archived) else {
                return Ok(Err(LeaveRefusal::UnknownType));
            };
            if !kind.details.has_balance {
                return Ok(Err(LeaveRefusal::NoBalance));
            }
            Some(kind)
        }
        None => None,
    };
    if asked.day < tenancy::today().checked_sub(laravel::time::ToSpan::days(BACKDATE_DAYS))? {
        return Ok(Err(LeaveRefusal::TooOld));
    }
    let people = ports.organization().people().all(scope).await?;
    let mut working_ids = asked.working_ids;
    working_ids.sort_unstable();
    working_ids.dedup();
    if working_ids
        .iter()
        .any(|id| !people.iter().any(|person| person.id == *id))
    {
        return Ok(Err(LeaveRefusal::UnknownEmployee));
    }

    laravel::db::transaction(async |_| {
        // One declaration at a time, so that two cannot take the same day.
        ports.leave().lock(scope, 0).await?;
        let taken = ports.leave().collective_days(scope, asked.day, asked.day).await?;
        if !taken.is_empty() {
            return Ok(Err(LeaveRefusal::DayTaken));
        }
        let made = ports
            .leave()
            .add_collective_day(
                scope,
                CollectiveDay {
                    id: 0,
                    day: asked.day,
                    name: asked.name.trim().to_owned(),
                    leave_type_id: asked.leave_type_id,
                    working_ids,
                },
                &actor.sub,
            )
            .await?;
        let mut deducted = 0;
        if let Some(kind) = &kind {
            for person in people.iter().filter(|person| made.takes(person.id)) {
                deducted += u32::from(deduct(ports, scope, actor, kind, person, &made).await?);
            }
        }
        let entry = AuditEntry {
            action: AuditAction::CollectiveDeclared,
            subject: format!("collective_day:{}", made.id),
            meta: json!({
                "day": made.day.to_string(),
                "name": made.name,
                "leave_type_id": made.leave_type_id,
                "working_ids": made.working_ids,
                "deducted": deducted,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(deducted))
    })
    .await
}

/// Whether a day of leave was taken from this person for it.
async fn deduct(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &User,
    kind: &LeaveType,
    person: &Person,
    made: &CollectiveDay,
) -> laravel::Result<bool> {
    let gone = person.has_left && person.left_on.is_none_or(|left| made.day >= left);
    let eligible = ineligibility(kind, person.joined_on, person.employment_type.as_deref(), made.day).is_none();
    if gone || !eligible {
        return Ok(false);
    }
    let due = ports
        .calendar()
        .day_kinds(scope, person.id, made.day, made.day)
        .await?
        .iter()
        .any(|(_, kind)| *kind == DayKind::Workday);
    if !due {
        return Ok(false);
    }
    ports.leave().lock(scope, person.id).await?;
    // Leave already asked for that day is counted by the request itself.
    let covered: Days = ports
        .leave()
        .requests_of(scope, person.id)
        .await?
        .iter()
        .filter(|one| matches!(one.status, LeaveStatus::Pending | LeaveStatus::Approved))
        .filter(|one| one.starts_on <= made.day && one.ends_on >= made.day)
        .map(|one| {
            if one.portion.is_some() {
                Days::halves(1)
            } else {
                Days::whole(1)
            }
        })
        .sum();
    let days = Days::whole(1) - covered;
    if days <= Days::default() {
        return Ok(false);
    }
    let entry = LedgerEntry {
        employee_id: person.id,
        leave_type_id: kind.id,
        kind: EntryKind::Used,
        days: -days,
        effective_on: tenancy::today(),
        period: Some(format!("collective:{}", made.id)),
        request_id: None,
        note: Some(made.name.clone()),
        recorded_by_sub: actor.sub.clone(),
    };
    ports.leave().record(scope, &entry).await?;

    Ok(true)
}

/// Undoes a declaration, and gives back what it took.
pub async fn withdraw(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.leave().lock(scope, 0).await?;
        if !ports.leave().remove_collective_day(scope, id).await? {
            return Ok(Err(LeaveRefusal::UnknownRequest));
        }
        let period = format!("collective:{id}");
        let taken: Vec<LedgerEntry> = ports
            .leave()
            .ledger(scope, None)
            .await?
            .into_iter()
            .filter(|entry| entry.period.as_deref() == Some(&period))
            .collect();
        for entry in taken {
            ports.leave().lock(scope, entry.employee_id).await?;
            let back = LedgerEntry {
                kind: EntryKind::Reversal,
                days: -entry.days,
                effective_on: tenancy::today(),
                period: Some(format!("collective-void:{id}")),
                recorded_by_sub: actor.sub.clone(),
                ..entry
            };
            ports.leave().record(scope, &back).await?;
        }
        let audit = AuditEntry {
            action: AuditAction::CollectiveWithdrawn,
            subject: format!("collective_day:{id}"),
            meta: json!({}),
        };
        ports.journal().audit(tenant, Some(actor), audit).await?;

        Ok(Ok(()))
    })
    .await
}
