//! A day the whole company takes off. Those who keep working are named; everyone else is expected
//! by nobody, and those who have the chosen kind of leave give a day of it.

use serde_json::json;

use crate::domains::attendance::DayKind;
use crate::domains::leave::application::commands::Declaring;
use crate::domains::leave::application::ports::{Calendar, Journal, Ports};
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{
    AuditAction, AuditEntry, BACKDATE_DAYS, CollectiveDay, Days, EntryKind, LeaveRefusal, LeaveRequest, LeaveStatus,
    LeaveType, LedgerEntry, ineligibility,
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
                deducted += u32::from(deduct(ports, scope, &actor.sub, kind, person, &made, None).await?);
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

/// Takes what collective days are still owed once a request that covered them no longer does. Call
/// it after the request is closed, holding the declarations' lock and then the person's.
pub(super) async fn take_uncovered(
    ports: &impl Ports,
    scope: TenantScope,
    closed: &LeaveRequest,
    by_sub: &str,
) -> laravel::Result<()> {
    let made = ports
        .leave()
        .collective_days(scope, closed.starts_on, closed.ends_on)
        .await?;
    if made.is_empty() {
        return Ok(());
    }
    let types = ports.leave().types(scope).await?;
    let people = ports.organization().people().all(scope).await?;
    let Some(person) = people.iter().find(|one| one.id == closed.employee_id) else {
        return Ok(());
    };
    for made in made.iter().filter(|made| made.takes(person.id)) {
        let Some(kind) = types.iter().find(|one| Some(one.id) == made.leave_type_id) else {
            continue;
        };
        deduct(ports, scope, by_sub, kind, person, made, Some(closed.id)).await?;
    }

    Ok(())
}

/// Whether a movement's period is `tag`, or a later one of the same collective day.
fn under(period: Option<&str>, tag: &str) -> bool {
    period
        .and_then(|period| period.strip_prefix(tag))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
}

/// Whether a day of leave was taken from this person for it. `after` is the closed request this is
/// run again for, since one person has one movement for each period.
async fn deduct(
    ports: &impl Ports,
    scope: TenantScope,
    by_sub: &str,
    kind: &LeaveType,
    person: &Person,
    made: &CollectiveDay,
    after: Option<u64>,
) -> laravel::Result<bool> {
    let gone = person.has_left && person.left_on.is_none_or(|left| made.day >= left);
    // Nothing is taken for a day before their first.
    let not_yet = person.incoming && person.joined_on.is_none_or(|joined| made.day < joined);
    let eligible = ineligibility(kind, person.joined_on, person.employment_type.as_deref(), made.day).is_none();
    if gone || not_yet || !eligible {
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
    let tag = format!("collective:{}", made.id);
    let already: Days = ports
        .leave()
        .ledger(scope, Some(person.id))
        .await?
        .iter()
        .filter(|entry| entry.leave_type_id == kind.id && under(entry.period.as_deref(), &tag))
        .map(|entry| -entry.days)
        .sum();
    let days = Days::whole(1) - covered - already;
    if days <= Days::default() {
        return Ok(false);
    }
    let entry = LedgerEntry {
        employee_id: person.id,
        leave_type_id: kind.id,
        kind: EntryKind::Used,
        days: -days,
        effective_on: made.day,
        period: Some(after.map_or_else(|| tag.clone(), |request| format!("{tag}:{request}"))),
        request_id: None,
        note: Some(made.name.clone()),
        recorded_by_sub: by_sub.to_owned(),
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
            .filter(|entry| under(entry.period.as_deref(), &period))
            .collect();
        for entry in taken {
            ports.leave().lock(scope, entry.employee_id).await?;
            let back = LedgerEntry {
                kind: EntryKind::Reversal,
                days: -entry.days,
                period: entry
                    .period
                    .as_deref()
                    .map(|taken| taken.replacen("collective:", "collective-void:", 1)),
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
