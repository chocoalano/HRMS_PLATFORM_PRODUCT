//! Arranging who is due when. HR arranges anyone; a manager their own direct reports.

use std::collections::HashSet;

use laravel::db;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::attendance::application::commands::FillRoster;
use crate::domains::attendance::application::ports::{Journal, Ports};
use crate::domains::attendance::domain::repositories::{
    CorrectionRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, CorrectionStatus, Hours, RosterEntry, RosterRefusal, Shift,
};
use crate::domains::organization::{People as _, Person, Ports as _, manage_reporting, manager_on};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<(), RosterRefusal>>;

/// The longest stretch one request fills.
const LONGEST_DAYS: i32 = 62;

/// Whose attendance someone may see or arrange.
#[derive(Debug)]
pub struct Viewer {
    /// Their own record, when their account is linked to one.
    pub employee_id: Option<u64>,
    /// Everyone's, by permission.
    pub all: bool,
    /// Who reports to them directly today.
    pub team: HashSet<u64>,
}

impl Viewer {
    /// Whether they arrange or oversee this person: by permission, or as their manager.
    pub fn oversees(&self, employee_id: u64) -> bool {
        self.all && branch_access::sees(employee_id) || self.team.contains(&employee_id)
    }

    /// The people they oversee who are still here.
    pub fn overseen<'a>(&self, people: &'a [Person]) -> Vec<&'a Person> {
        people
            .iter()
            .filter(|person| !person.has_left && self.oversees(person.id))
            .collect()
    }
}

/// Who the person is here. `all` says whether they hold the permission that covers everyone.
pub async fn viewer(ports: &impl Ports, scope: TenantScope, actor: &User, all: bool) -> laravel::Result<Viewer> {
    let people = ports.organization().people().all(scope).await?;
    let me = people
        .iter()
        .find(|person| person.user_id == Some(actor.id) && person.here())
        .map(|person| person.id);
    let mut team = HashSet::new();
    if let Some(me) = me {
        let lines = manage_reporting::lines(ports.organization(), scope).await?;
        let today = tenancy::today();
        team.extend(
            people
                .iter()
                .filter(|person| manager_on(&lines, person.id, today) == Some(me))
                .map(|person| person.id),
        );
    }

    Ok(Viewer {
        employee_id: me,
        all,
        team,
    })
}

/// One day of one person, and what is to become of it.
struct Change {
    employee_id: u64,
    date: Date,
    remove: Vec<u64>,
    add: Option<Option<(u64, Hours)>>,
}

/// Puts the shift, or the day off, on every chosen day. All of it or none.
pub async fn fill(ports: &impl Ports, tenant: &Tenant, actor: &User, viewer: &Viewer, asked: FillRoster) -> Outcome {
    let scope = TenantScope::of(tenant);
    let people = ports.organization().people().all(scope).await?;
    let mut chosen = asked.employee_ids.clone();
    chosen.sort_unstable();
    chosen.dedup();
    if let Some(refusal) = not_allowed(viewer, &people, &chosen) {
        return Ok(Err(refusal));
    }
    let length = asked.from.until(asked.to)?.get_days();
    if chosen.is_empty() || !(0..LONGEST_DAYS).contains(&length) {
        return Ok(Err(RosterRefusal::BadPeriod));
    }

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let shift = match asked.shift_id {
            None => None,
            Some(id) => {
                let shifts = ports.rosters().shifts(scope).await?;
                let Some(shift) = shifts.iter().find(|shift| shift.id == id && !shift.archived) else {
                    return Ok(Err(RosterRefusal::UnknownShift));
                };
                Some((shift.id, shift.details.hours))
            }
        };
        let entries = around(ports, scope, asked.from, asked.to).await?;

        let mut days = Vec::new();
        for offset in 0..=length {
            let date = asked.from.checked_add(offset.days())?;
            if asked.weekdays.contains(&weekday(date)) {
                days.push(date);
            }
        }
        let mut changes = Vec::new();
        for &employee_id in &chosen {
            let theirs: Vec<&RosterEntry> = entries.iter().filter(|one| one.employee_id == employee_id).collect();
            for &date in &days {
                let on_day: Vec<&&RosterEntry> = theirs.iter().filter(|one| one.work_date == date).collect();
                let change = match shift {
                    // A day off takes the place of everything on the day.
                    None => Change {
                        employee_id,
                        date,
                        remove: on_day
                            .iter()
                            .filter(|one| one.hours.is_some())
                            .map(|one| one.id)
                            .collect(),
                        add: on_day.iter().all(|one| one.hours.is_some()).then_some(None),
                    },
                    Some(shift) => {
                        // An entry keeps the hours it was made with, so one from before the shift's
                        // hours changed is replaced rather than taken for what is asked.
                        let same = on_day
                            .iter()
                            .find(|one| one.shift_id == Some(shift.0) && one.hours == Some(shift.1))
                            .map(|one| one.id);

                        Change {
                            employee_id,
                            date,
                            // A split keeps the other shifts; either way a day off gives way.
                            remove: on_day
                                .iter()
                                .filter(|one| {
                                    if asked.split {
                                        one.hours.is_none() || one.shift_id == Some(shift.0) && Some(one.id) != same
                                    } else {
                                        Some(one.id) != same
                                    }
                                })
                                .map(|one| one.id)
                                .collect(),
                            add: same.is_none().then_some(Some(shift)),
                        }
                    }
                };
                changes.push(change);
            }
        }
        let worked = worked(ports, scope, asked.from, asked.to).await?;
        if let Some(change) = changes.iter().find(|change| {
            (!change.remove.is_empty() || change.add.is_some()) && worked.contains(&(change.employee_id, change.date))
        }) {
            return Ok(Err(RosterRefusal::Worked {
                employee: name_of(&people, change.employee_id),
                date: change.date.to_string(),
            }));
        }
        if let Some((employee_id, date)) = clash(&entries, &changes) {
            return Ok(Err(RosterRefusal::Overlap {
                employee: name_of(&people, employee_id),
                date: date.to_string(),
            }));
        }

        for change in &changes {
            for id in &change.remove {
                ports.rosters().remove_entry(scope, *id).await?;
            }
            if let Some(shift) = change.add {
                ports
                    .rosters()
                    .add_entry(scope, change.employee_id, change.date, shift)
                    .await?;
            }
        }
        let entry = AuditEntry {
            action: AuditAction::RosterSet,
            subject: "roster".to_owned(),
            meta: json!({
                "employees": chosen,
                "from": asked.from.to_string(),
                "to": asked.to.to_string(),
                "weekdays": asked.weekdays,
                "shift": asked.shift_id,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn remove(ports: &impl Ports, tenant: &Tenant, actor: &User, viewer: &Viewer, entry_id: u64) -> Outcome {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let Some(found) = ports.rosters().entry(scope, entry_id).await? else {
            return Ok(Err(RosterRefusal::NotFound));
        };
        if !viewer.oversees(found.employee_id) {
            return Ok(Err(RosterRefusal::NotTheirs));
        }
        let worked = worked(ports, scope, found.work_date, found.work_date).await?;
        if worked.contains(&(found.employee_id, found.work_date)) {
            let people = ports.organization().people().all(scope).await?;

            return Ok(Err(RosterRefusal::Worked {
                employee: name_of(&people, found.employee_id),
                date: found.work_date.to_string(),
            }));
        }
        ports.rosters().remove_entry(scope, entry_id).await?;
        let entry = AuditEntry {
            action: AuditAction::RosterRemoved,
            subject: format!("employee:{}", found.employee_id),
            meta: json!({ "entry": entry_id, "date": found.work_date.to_string() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Repeats the week before `week` onto it, on the days that have nothing yet: which shift is worked
/// when, with the hours each shift has now.
pub async fn copy_week(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    viewer: &Viewer,
    week: Date,
    employee_ids: &[u64],
) -> Outcome {
    let scope = TenantScope::of(tenant);
    let people = ports.organization().people().all(scope).await?;
    if let Some(refusal) = not_allowed(viewer, &people, employee_ids) {
        return Ok(Err(refusal));
    }
    let start = monday_of(week)?;
    let (from, to) = (start, start.checked_add(6.days())?);

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let entries = around(ports, scope, from.checked_sub(7.days())?, to).await?;
        let worked = worked(ports, scope, from, to).await?;
        let shifts = ports.rosters().shifts(scope).await?;
        let mut changes = Vec::new();
        for entry in &entries {
            let date = entry.work_date.checked_add(7.days())?;
            if !employee_ids.contains(&entry.employee_id) || date < from || date > to {
                continue;
            }
            // A shift since archived is left out; a day off stays one.
            let shift = match entry.shift_id {
                Some(id) => match shifts.iter().find(|shift| shift.id == id && !shift.archived) {
                    Some(shift) => Some((id, shift.details.hours)),
                    None => continue,
                },
                None => None,
            };
            let taken = entries
                .iter()
                .any(|one| one.employee_id == entry.employee_id && one.work_date == date)
                || worked.contains(&(entry.employee_id, date));
            if !taken {
                changes.push(Change {
                    employee_id: entry.employee_id,
                    date,
                    remove: Vec::new(),
                    add: Some(shift),
                });
            }
        }
        if let Some((employee_id, date)) = clash(&entries, &changes) {
            return Ok(Err(RosterRefusal::CopyOverlap {
                employee: name_of(&people, employee_id),
                date: date.to_string(),
            }));
        }
        for change in &changes {
            if let Some(shift) = change.add {
                ports
                    .rosters()
                    .add_entry(scope, change.employee_id, change.date, shift)
                    .await?;
            }
        }
        let entry = AuditEntry {
            action: AuditAction::RosterSet,
            subject: "roster".to_owned(),
            meta: json!({ "copied_to": start.to_string(), "employees": employee_ids, "days": changes.len() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// The days rostered from `from` to `to`, and every shift, archived ones too, for their names.
pub async fn scheduled(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<(Vec<Shift>, Vec<RosterEntry>)> {
    Ok((
        ports.rosters().shifts(scope).await?,
        ports.rosters().entries(scope, from, to).await?,
    ))
}

/// The Monday of the week the day is in.
pub fn monday_of(day: Date) -> laravel::Result<Date> {
    Ok(day.checked_sub(i32::from(weekday(day) - 1).days())?)
}

fn weekday(day: Date) -> u8 {
    day.weekday().to_monday_one_offset().unsigned_abs()
}

/// Who has punched on which day of the period. Those days stay as they were.
pub(super) async fn worked(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<HashSet<(u64, Date)>> {
    let punches = ports.punches().between(scope, from, to).await?;
    let corrections = ports.corrections().between(scope, from, to).await?;
    let asked = corrections
        .iter()
        .filter(|one| matches!(one.status, CorrectionStatus::Pending | CorrectionStatus::Approved));

    Ok(punches
        .iter()
        .map(|punch| (punch.employee_id, punch.work_date))
        .chain(asked.map(|one| (one.employee_id, one.work_date)))
        .collect())
}

/// The entries of the period and of a day on each side, which a night shift can reach into.
async fn around(ports: &impl Ports, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<RosterEntry>> {
    ports.rosters().entries(scope, from.yesterday()?, to.tomorrow()?).await
}

fn not_allowed(viewer: &Viewer, people: &[Person], chosen: &[u64]) -> Option<RosterRefusal> {
    if !chosen.iter().all(|id| viewer.oversees(*id)) {
        return Some(RosterRefusal::NotTheirs);
    }
    let here = |id: &u64| people.iter().any(|person| person.id == *id && !person.has_left);

    (!chosen.iter().all(here)).then_some(RosterRefusal::UnknownEmployee)
}

fn name_of(people: &[Person], id: u64) -> String {
    people
        .iter()
        .find(|person| person.id == id)
        .map_or_else(String::new, |person| person.name.clone())
}

/// The first day on which the changes would have someone due twice at once.
fn clash(entries: &[RosterEntry], changes: &[Change]) -> Option<(u64, Date)> {
    let removed: HashSet<u64> = changes
        .iter()
        .flat_map(|change| change.remove.iter().copied())
        .collect();
    let kept: Vec<(u64, Date, Hours)> = entries
        .iter()
        .filter(|one| !removed.contains(&one.id))
        .filter_map(|one| Some((one.employee_id, one.work_date, one.hours?)))
        .collect();
    let added: Vec<(u64, Date, Hours)> = changes
        .iter()
        .filter_map(|change| Some((change.employee_id, change.date, change.add??.1)))
        .collect();

    added.iter().enumerate().find_map(|(at, &(employee_id, date, hours))| {
        kept.iter()
            .chain(&added[..at])
            .any(|&(other, other_date, other_hours)| {
                other == employee_id && hours.clashes(date, other_hours, other_date)
            })
            .then_some((employee_id, date))
    })
}
