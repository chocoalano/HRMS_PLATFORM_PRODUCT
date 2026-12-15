//! The holidays and the working week, and what they make of a person's days.

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, Ports};
use crate::domains::attendance::domain::repositories::{CalendarRepository, RosterRepository};
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, CalendarRefusal, DayKind, WEEK_DAYS, WorkCalendar, day_kind,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Five days unless the tenant works six.
pub async fn week_days(ports: &impl Ports, scope: TenantScope) -> laravel::Result<u8> {
    Ok(ports.calendar().week_days(scope).await?.unwrap_or(5))
}

pub async fn calendar(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<WorkCalendar> {
    Ok(WorkCalendar {
        week_days: week_days(ports, scope).await?,
        holidays: ports.calendar().holidays(scope, from, to).await?,
    })
}

/// What each day from `from` to `to` is for one person.
pub async fn day_kinds(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<(Date, DayKind)>> {
    let calendar = calendar(ports, scope, from, to).await?;
    let rostered = ports.rosters().entries_of(scope, employee_id, from, to).await?;
    let mut days = Vec::new();
    let mut day = from;
    while day <= to {
        let holiday = calendar.holidays.iter().any(|one| one.day == day);
        days.push((day, day_kind(day, &rostered, holiday, calendar.week_days)));
        day = day.checked_add(1.day())?;
    }

    Ok(days)
}

pub async fn add_holiday(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    day: Date,
    name: &str,
) -> laravel::Result<Result<(), CalendarRefusal>> {
    let scope = TenantScope::of(tenant);
    // Not in a transaction: a day taken is told by the unique violation, which would abort one.
    let Some(holiday) = ports.calendar().add_holiday(scope, day, name.trim()).await? else {
        return Ok(Err(CalendarRefusal::DateTaken));
    };
    let entry = AuditEntry {
        action: AuditAction::HolidayAdded,
        subject: format!("holiday:{}", holiday.id),
        meta: json!({ "day": holiday.day.to_string(), "name": holiday.name }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Ok(()))
}

pub async fn remove_holiday(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(holiday) = ports.calendar().remove_holiday(scope, id).await? else {
            return Ok(false);
        };
        let entry = AuditEntry {
            action: AuditAction::HolidayRemoved,
            subject: format!("holiday:{id}"),
            meta: json!({ "day": holiday.day.to_string(), "name": holiday.name }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(true)
    })
    .await
}

pub async fn set_week_days(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    days: u8,
) -> laravel::Result<Result<(), CalendarRefusal>> {
    if !WEEK_DAYS.contains(&days) {
        return Ok(Err(CalendarRefusal::UnknownWeek));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.calendar().save_week_days(scope, days).await?;
        let entry = AuditEntry {
            action: AuditAction::WorkWeekSaved,
            subject: "work_calendar".to_owned(),
            meta: json!({ "week_days": days }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}
