//! Telling someone, and their manager, that a shift has begun without them clocking in. Once per
//! shift. It says nothing about why.

use laravel::db;
use laravel::time::ToSpan;

use crate::domains::attendance::application::ports::{Outreach, Ports};
use crate::domains::attendance::application::services::report_attendance::Excuses;
use crate::domains::attendance::domain::repositories::{
    CorrectionRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{CorrectionStatus, Direction, Review, Zone, clock_of};
use crate::domains::organization::{People as _, Person, Ports as _, manage_reporting, manager_on};
use crate::shared::tenancy::{Tenant, TenantScope};

/// How long past the tolerance before anyone is told.
const AFTER_MINUTES: i64 = 30;

/// The number of shifts someone was told about.
pub async fn run(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let today = crate::shared::tenancy::date_of(now);
    // A day on each side, for night shifts and for the zones ahead.
    let (from, to) = (today.yesterday()?, today.tomorrow()?);
    let entries = ports.rosters().entries(scope, from, to).await?;
    let punches = ports.punches().between(scope, from, to).await?;
    let corrections = ports.corrections().between(scope, from, to).await?;
    let sites = ports.sites().sites(scope).await?;
    let assignments = ports.sites().assignments(scope).await?;
    let people = ports.organization().people().all(scope).await?;
    let lines = manage_reporting::lines(ports.organization(), scope).await?;

    let excuses = Excuses::read(ports, scope, from, to).await?;

    let mut told = 0;
    for entry in entries.iter().filter(|entry| !entry.alerted) {
        let Some(hours) = entry.hours else { continue };
        let Some(person) = people
            .iter()
            .find(|person| person.id == entry.employee_id && !person.has_left)
        else {
            continue;
        };
        let zone = assignments
            .iter()
            .filter(|one| one.employee_id == person.id && one.holds_on(entry.work_date))
            .find_map(|one| sites.iter().find(|site| site.id == one.site_id))
            .map_or(Zone::fallback(), |site| site.details.zone);
        let (start, end) = hours.bounds(entry.work_date, zone)?;
        // A morning off moves what is due to the middle of the shift.
        let start = if excuses.late_start(person.id, entry.work_date) {
            hours.middle(entry.work_date, zone)?
        } else {
            start
        };
        let due = start.checked_add((i64::from(hours.tolerance_minutes) + AFTER_MINUTES).minutes())?;
        // Once it is over it is an exception on the report, not something to hurry about.
        if now < due || now >= end {
            continue;
        }
        let came = punches.iter().any(|punch| {
            punch.roster_entry_id == Some(entry.id)
                && punch.direction == Direction::In
                && punch.review != Review::Rejected
        });
        let explained = corrections.iter().any(|one| {
            one.roster_entry_id == Some(entry.id)
                && one.clock_in.is_some()
                && matches!(one.status, CorrectionStatus::Pending | CorrectionStatus::Approved)
        });
        if came || explained || excuses.covers(person.id, entry.work_date) {
            continue;
        }

        let key = format!("attendance:missing:{}", entry.id);
        let starts = clock_of(hours.start_minute);
        let manager = manager_on(&lines, person.id, entry.work_date)
            .and_then(|id| people.iter().find(|one| one.id == id && !one.has_left));
        db::transaction(async |_| {
            tell(
                ports,
                tenant,
                Some(person),
                &key,
                &format!("Anda belum absen masuk untuk shift pukul {starts}."),
                "/attendance",
            )
            .await?;
            let theirs = format!("{} belum absen masuk untuk shift pukul {starts}.", person.name);
            tell(ports, tenant, manager, &key, &theirs, "/attendance/reports").await?;
            ports.rosters().mark_alerted(scope, entry.id).await
        })
        .await?;
        told += 1;
    }

    Ok(told)
}

/// Leaves the notice for the person, when they have an account to read it with.
async fn tell(
    ports: &impl Ports,
    tenant: &Tenant,
    person: Option<&Person>,
    key: &str,
    title: &str,
    link: &str,
) -> laravel::Result<()> {
    let Some(user_id) = person.and_then(|person| person.user_id) else {
        return Ok(());
    };
    if let Some(sub) = ports.outreach().sub_of(tenant, user_id).await? {
        ports.outreach().notify(tenant, &sub, key, title, link).await?;
    }

    Ok(())
}
