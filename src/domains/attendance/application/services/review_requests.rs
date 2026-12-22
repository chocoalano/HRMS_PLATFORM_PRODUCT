//! Asking for a day to be put right, and deciding what was asked or flagged. What was punched is
//! never rewritten.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use laravel::db;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use crate::domains::attendance::application::commands::CorrectionCommand;
use crate::domains::attendance::application::ports::{Journal, Outreach, Ports, PrivateFiles};
use crate::domains::attendance::domain::repositories::{
    CorrectionRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{
    Assignment, AuditAction, AuditEntry, CORRECTION_APPROVED, CORRECTION_DAYS, CORRECTION_DECIDED, Correction,
    CorrectionRefusal, CorrectionStatus, DecisionRefusal, Direction, Punch, Punched, Review, Reviewer, RosterEntry,
    Shift, Site, Zone, corrected, correction_times, may_decide, reviews,
};
use crate::domains::organization::{People as _, Ports as _, Route, manage_delegations, manage_reporting};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Requested = laravel::Result<Result<Correction, CorrectionRefusal>>;
pub type Decided = laravel::Result<Result<(), DecisionRefusal>>;

/// Who is looking. `approve` says whether they hold the permission to decide for anyone.
pub async fn reviewer(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &User,
    approve: bool,
) -> laravel::Result<Reviewer> {
    let me = manage_delegations::person_of(ports.organization(), scope, actor.id).await?;

    Ok(Reviewer {
        employee_id: me.map(|person| person.id),
        sub: actor.sub.clone(),
        approve,
    })
}

pub async fn request(ports: &impl Ports, tenant: &Tenant, actor: &User, command: CorrectionCommand) -> Requested {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(CorrectionRefusal::NotEmployee));
    };
    let now = laravel::now().timestamp();

    db::transaction(async |_| {
        ports.punches().lock(scope, person.id).await?;
        let zone = zone_of(ports, scope, person.id, command.work_date).await?;
        let today = zone.date(now);
        if command.work_date > today || command.work_date < today.checked_sub(CORRECTION_DAYS.days())? {
            return Ok(Err(CorrectionRefusal::OutOfReach));
        }
        if command.clock_in.is_none() && command.clock_out.is_none() {
            return Ok(Err(CorrectionRefusal::NoTimes));
        }

        let entries = ports
            .rosters()
            .entries_of(scope, person.id, command.work_date, command.work_date)
            .await?;
        let mut shifts = entries.iter().filter(|entry| entry.hours.is_some());
        let entry = match command.entry_id {
            None => {
                let first = shifts.next();
                if shifts.next().is_some() {
                    return Ok(Err(CorrectionRefusal::WhichShift));
                }
                first
            }
            Some(id) => match shifts.find(|entry| entry.id == id) {
                Some(entry) => Some(entry),
                None => return Ok(Err(CorrectionRefusal::UnknownShift)),
            },
        };
        let entry_id = entry.map(|entry| entry.id);
        let recorded = arrival(ports, scope, person.id, command.work_date, entry_id).await?;
        let (clock_in, clock_out) = correction_times(
            command.work_date,
            entry,
            command.clock_in,
            command.clock_out,
            zone,
            recorded,
        )?;
        if clock_in.into_iter().chain(clock_out).any(|at| at > now) {
            return Ok(Err(CorrectionRefusal::NotYet));
        }
        if clock_in
            .or(recorded)
            .zip(clock_out)
            .is_some_and(|(came, left)| left <= came)
        {
            return Ok(Err(CorrectionRefusal::OutBeforeIn));
        }
        let waiting = ports
            .corrections()
            .of(scope, person.id, command.work_date, command.work_date)
            .await?
            .iter()
            .any(|one| one.status == CorrectionStatus::Pending && one.roster_entry_id == entry_id);
        if waiting {
            return Ok(Err(CorrectionRefusal::AlreadyWaiting));
        }

        let (evidence_path, evidence_name) = match &command.evidence {
            Some(file) => {
                let path = ports
                    .files()
                    .keep(tenant, "attendance-evidence", &file.contents)
                    .await?;

                (Some(path), Some(file.name.clone()))
            }
            None => (None, None),
        };
        let correction = Correction {
            id: 0,
            employee_id: person.id,
            work_date: command.work_date,
            roster_entry_id: entry_id,
            clock_in,
            clock_out,
            reason: command.reason.clone(),
            evidence_path,
            evidence_name,
            status: CorrectionStatus::Pending,
            requested_by_sub: actor.sub.clone(),
            decided_at: None,
            note: None,
        };
        let correction = ports.corrections().add(scope, correction).await?;
        let key = waiting_key(correction.id);
        let title = correction_title(&person.name, correction.work_date);
        tell_deciders(ports, tenant, person.id, None, &actor.sub, &key, &title).await?;
        let entry = AuditEntry {
            action: AuditAction::CorrectionRequested,
            subject: format!("employee:{}", person.id),
            meta: json!({ "correction": correction.id, "date": correction.work_date.to_string() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(correction))
    })
    .await
}

/// When the person is already counted as having arrived for this shift of the day.
async fn arrival(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    day: Date,
    entry_id: Option<u64>,
) -> laravel::Result<Option<Timestamp>> {
    let punched: Vec<Punched> = ports
        .punches()
        .of(scope, employee_id, day, day)
        .await?
        .iter()
        .map(Punched::from)
        .collect();
    let punched = corrected(punched, &ports.corrections().of(scope, employee_id, day, day).await?);

    Ok(punched
        .iter()
        .filter(|one| one.work_date == day && one.entry_id == entry_id)
        .filter(|one| one.direction == Direction::In && one.review != Review::Rejected)
        .map(|one| one.at)
        .min())
}

/// Tells whoever decides for this person: their manager, or else those who approve attendance.
/// `aside` is someone with a stake in it, who therefore is not asked. Nobody is asked about their
/// own.
pub(super) async fn tell_deciders(
    ports: &impl Ports,
    tenant: &Tenant,
    employee_id: u64,
    aside: Option<u64>,
    asked_by: &str,
    key: &str,
    title: &str,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let route = manage_reporting::route_for(ports.organization(), scope, employee_id, today).await?;
    let people = ports.organization().people().all(scope).await?;
    let account = |id: u64| {
        people
            .iter()
            .find(|one| one.id == id && one.here())
            .and_then(|one| one.user_id)
    };
    let manager = route
        .steps
        .first()
        .filter(|step| Some(step.employee_id) != aside)
        .and_then(|step| account(step.employee_id));
    if let Some(user_id) = manager
        && let Some(sub) = ports.outreach().sub_of(tenant, user_id).await?
        && sub != asked_by
    {
        return ports
            .outreach()
            .notify(tenant, &sub, key, title, "/attendance/approvals")
            .await;
    }
    let mut except = vec![asked_by.to_owned()];
    for user_id in [Some(employee_id), aside].into_iter().flatten().filter_map(account) {
        except.extend(ports.outreach().sub_of(tenant, user_id).await?);
    }

    ports
        .outreach()
        .ask_approvers(tenant, employee_id, &except, key, title)
        .await
}

fn correction_title(name: &str, day: Date) -> String {
    format!("{name} mengajukan koreksi absensi {}.", day.strftime("%d/%m/%Y"))
}

/// The key and words of a flagged punch that waits for review.
pub(super) fn flagged(punch_id: u64, name: &str, day: Date) -> (String, String) {
    (
        format!("attendance:punch:{punch_id}"),
        format!("Absen {name} tanggal {} perlu ditinjau.", day.strftime("%d/%m/%Y")),
    )
}

fn outcome(what: &str, day: Date, approved: bool, note: Option<&str>) -> String {
    let day = day.strftime("%d/%m/%Y");
    match (approved, note) {
        (true, _) => format!("{what} {day} disetujui."),
        (false, Some(why)) => format!("{what} {day} ditolak: {why}"),
        (false, None) => format!("{what} {day} ditolak."),
    }
}

/// Takes back one's own request while it still waits.
pub async fn withdraw(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Decided {
    let scope = TenantScope::of(tenant);
    let me = manage_delegations::person_of(ports.organization(), scope, actor.id).await?;

    db::transaction(async |_| {
        let found = ports.corrections().find(scope, id).await?;
        let Some(found) = found.filter(|one| Some(one.employee_id) == me.as_ref().map(|person| person.id)) else {
            return Ok(Err(DecisionRefusal::NotFound));
        };
        ports.punches().lock(scope, found.employee_id).await?;
        if !ports
            .corrections()
            .decide(scope, id, CorrectionStatus::Withdrawn, &actor.sub, None)
            .await?
        {
            return Ok(Err(DecisionRefusal::Decided));
        }
        let entry = AuditEntry {
            action: AuditAction::CorrectionWithdrawn,
            subject: format!("employee:{}", found.employee_id),
            meta: json!({ "correction": id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports.outreach().settled(tenant, &waiting_key(id)).await?;

        Ok(Ok(()))
    })
    .await
}

/// Where the notice of a correction that waits is kept.
fn waiting_key(id: u64) -> String {
    format!("attendance:correction:{id}")
}

/// Asks whoever may decide only since it was raised, and brings up again what has waited past
/// the queue's limit.
pub async fn chase(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let people = ports.organization().people().all(scope).await?;
    let name = |id: u64| {
        people
            .iter()
            .find(|one| one.id == id)
            .map_or("Seorang karyawan", |one| one.name.as_str())
    };
    for one in ports.corrections().pending(scope).await? {
        let key = waiting_key(one.id);
        let title = correction_title(name(one.employee_id), one.work_date);
        let asked_by = &one.requested_by_sub;
        tell_deciders(ports, tenant, one.employee_id, None, asked_by, &key, &title).await?;
        if let Some(again) = ports.outreach().due(tenant, "correction", &key).await? {
            let title = again.title(&title);
            tell_deciders(ports, tenant, one.employee_id, None, asked_by, &again.key, &title).await?;
        }
    }
    let now = laravel::now().timestamp();
    for punch in ports.punches().pending(scope).await? {
        if punch.awaits_departure(now) {
            continue;
        }
        let (key, title) = flagged(punch.id, name(punch.employee_id), punch.work_date);
        tell_deciders(ports, tenant, punch.employee_id, None, "", &key, &title).await?;
    }

    Ok(())
}

/// What waits for this person's decision.
pub struct Queue {
    pub corrections: Vec<Waiting>,
    pub punches: Vec<Punch>,
    /// For the names of the shifts the corrections are about.
    pub shifts: Vec<Shift>,
    /// For the names of the places the punches were made at.
    pub sites: Vec<Site>,
}

/// A correction with the clock its times are read by and the shift of the day it is about.
pub struct Waiting {
    pub correction: Correction,
    pub zone: Zone,
    pub entry: Option<RosterEntry>,
}

pub async fn queue(ports: &impl Ports, scope: TenantScope, reviewer: &Reviewer) -> laravel::Result<Queue> {
    let mut routes = Routes::default();
    let mut corrections = Vec::new();
    for one in ports.corrections().pending(scope).await? {
        let route = routes.of(ports, scope, one.employee_id).await?;
        if may_decide(
            &towards(reviewer, one.employee_id),
            one.employee_id,
            Some(&one.requested_by_sub),
            route,
        ) {
            let zone = zone_of(ports, scope, one.employee_id, one.work_date).await?;
            let entry = match one.roster_entry_id {
                Some(id) => ports.rosters().entry(scope, id).await?,
                None => None,
            };
            corrections.push(Waiting {
                correction: one,
                zone,
                entry,
            });
        }
    }
    let mut punches = Vec::new();
    for one in ports.punches().pending(scope).await? {
        let route = routes.of(ports, scope, one.employee_id).await?;
        if may_decide(&towards(reviewer, one.employee_id), one.employee_id, None, route) {
            punches.push(one);
        }
    }

    Ok(Queue {
        corrections,
        punches,
        shifts: ports.rosters().shifts(scope).await?,
        sites: ports.sites().sites(scope).await?,
    })
}

pub async fn decide_correction(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    reviewer: &Reviewer,
    id: u64,
    approved: bool,
    note: Option<&str>,
) -> Decided {
    let scope = TenantScope::of(tenant);
    let note = note.map(str::trim).filter(|note| !note.is_empty());

    db::transaction(async |_| {
        let Some(found) = ports.corrections().find(scope, id).await? else {
            return Ok(Err(DecisionRefusal::NotFound));
        };
        let route = Routes::default().of(ports, scope, found.employee_id).await?.clone();
        if !may_decide(
            &towards(reviewer, found.employee_id),
            found.employee_id,
            Some(&found.requested_by_sub),
            &route,
        ) {
            return Ok(Err(DecisionRefusal::NotTheirs));
        }
        if !approved && note.is_none() {
            return Ok(Err(DecisionRefusal::ReasonRequired));
        }
        ports.punches().lock(scope, found.employee_id).await?;
        let status = if approved {
            CorrectionStatus::Approved
        } else {
            CorrectionStatus::Rejected
        };
        if !ports.corrections().decide(scope, id, status, &actor.sub, note).await? {
            return Ok(Err(DecisionRefusal::Decided));
        }
        let subject = format!("employee:{}", found.employee_id);
        let meta = json!({
            "correction": id,
            "employee_id": found.employee_id,
            "work_date": found.work_date.to_string(),
        });
        let action = if approved {
            AuditAction::CorrectionApproved
        } else {
            AuditAction::CorrectionRejected
        };
        let entry = AuditEntry {
            action,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports.outreach().settled(tenant, &waiting_key(id)).await?;
        let key = format!("attendance:correction:{id}:done");
        let title = outcome("Koreksi absensi", found.work_date, approved, note);
        ports
            .outreach()
            .notify(tenant, &found.requested_by_sub, &key, &title, "/attendance")
            .await?;
        let mut decided = meta.clone();
        decided["decision"] = json!(if approved { "approved" } else { "rejected" });
        ports
            .journal()
            .publish(tenant, Some(actor), CORRECTION_DECIDED, &subject, decided)
            .await?;
        if approved {
            ports
                .journal()
                .publish(tenant, Some(actor), CORRECTION_APPROVED, &subject, meta)
                .await?;
        }

        Ok(Ok(()))
    })
    .await
}

pub async fn review_punch(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    reviewer: &Reviewer,
    id: u64,
    approved: bool,
    note: Option<&str>,
) -> Decided {
    let scope = TenantScope::of(tenant);
    let note = note.map(str::trim).filter(|note| !note.is_empty());

    db::transaction(async |_| {
        let Some(found) = ports.punches().find(scope, id).await? else {
            return Ok(Err(DecisionRefusal::NotFound));
        };
        let route = Routes::default().of(ports, scope, found.employee_id).await?.clone();
        if !may_decide(&towards(reviewer, found.employee_id), found.employee_id, None, &route) {
            return Ok(Err(DecisionRefusal::NotTheirs));
        }
        if !approved && note.is_none() {
            return Ok(Err(DecisionRefusal::ReasonRequired));
        }
        ports.punches().lock(scope, found.employee_id).await?;
        let review = if approved { Review::Approved } else { Review::Rejected };
        if !ports.punches().review(scope, id, review, &actor.sub, note).await? {
            return Ok(Err(DecisionRefusal::Decided));
        }
        let entry = AuditEntry {
            action: if approved {
                AuditAction::PunchApproved
            } else {
                AuditAction::PunchRejected
            },
            subject: format!("employee:{}", found.employee_id),
            meta: json!({ "punch": id, "date": found.work_date.to_string() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        let (waiting, _) = flagged(id, "", found.work_date);
        ports.outreach().settled(tenant, &waiting).await?;
        let people = ports.organization().people().all(scope).await?;
        let account = people
            .iter()
            .find(|person| person.id == found.employee_id)
            .and_then(|person| person.user_id);
        if let Some(user_id) = account
            && let Some(sub) = ports.outreach().sub_of(tenant, user_id).await?
        {
            let key = format!("attendance:punch:{id}:done");
            let title = outcome("Absen", found.work_date, approved, note);
            ports
                .outreach()
                .notify(tenant, &sub, &key, &title, "/attendance")
                .await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// The picture of a punch, for its owner and those who review them; each look is recorded.
pub async fn selfie(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    reviewer: &Reviewer,
    punch_id: u64,
) -> laravel::Result<Option<Vec<u8>>> {
    let scope = TenantScope::of(tenant);
    let Some(punch) = ports.punches().find(scope, punch_id).await? else {
        return Ok(None);
    };
    let Some(path) = &punch.selfie_path else {
        return Ok(None);
    };
    if !may_see(ports, scope, reviewer, punch.employee_id).await? {
        return Ok(None);
    }
    let contents = ports.files().read(path).await?;
    let entry = AuditEntry {
        action: AuditAction::SelfieViewed,
        subject: format!("employee:{}", punch.employee_id),
        meta: json!({ "punch": punch_id }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Some(contents))
}

/// The paper sent with a correction, under its own name.
pub async fn evidence(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    reviewer: &Reviewer,
    correction_id: u64,
) -> laravel::Result<Option<(String, Vec<u8>)>> {
    let scope = TenantScope::of(tenant);
    let Some(correction) = ports.corrections().find(scope, correction_id).await? else {
        return Ok(None);
    };
    let Some((path, name)) = correction.evidence_path.as_ref().zip(correction.evidence_name.clone()) else {
        return Ok(None);
    };
    if !may_see(ports, scope, reviewer, correction.employee_id).await? {
        return Ok(None);
    }
    let contents = ports.files().read(path).await?;
    let entry = AuditEntry {
        action: AuditAction::EvidenceViewed,
        subject: format!("employee:{}", correction.employee_id),
        meta: json!({ "correction": correction_id }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(Some((name, contents)))
}

/// The reviewer as they stand towards this person: deciding for anyone stops at the branches they
/// are limited to, while being someone's manager does not.
pub(super) fn towards(reviewer: &Reviewer, subject: u64) -> Reviewer {
    Reviewer {
        employee_id: reviewer.employee_id,
        sub: reviewer.sub.clone(),
        approve: reviewer.approve && branch_access::sees(subject),
    }
}

async fn may_see(ports: &impl Ports, scope: TenantScope, reviewer: &Reviewer, subject: u64) -> laravel::Result<bool> {
    if reviewer.employee_id == Some(subject) {
        return Ok(true);
    }
    let mut routes = Routes::default();
    let route = routes.of(ports, scope, subject).await?;

    Ok(reviews(&towards(reviewer, subject), route))
}

/// Each person's route is asked for once.
#[derive(Default)]
struct Routes(HashMap<u64, Route>);

impl Routes {
    async fn of(&mut self, ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<&Route> {
        match self.0.entry(employee_id) {
            Entry::Occupied(known) => Ok(known.into_mut()),
            Entry::Vacant(unknown) => {
                let today = tenancy::today();
                let route = manage_reporting::route_for(ports.organization(), scope, employee_id, today).await?;

                Ok(unknown.insert(route))
            }
        }
    }
}

/// The clock the person's day is read by: that of where they were assigned on it.
pub(super) async fn zone_of(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    day: Date,
) -> laravel::Result<Zone> {
    let sites = ports.sites().sites(scope).await?;
    let assigned = ports.sites().assignments(scope).await?;

    Ok(zone_on(&sites, &assigned, employee_id, day))
}

pub(super) fn zone_on(sites: &[Site], assigned: &[Assignment], employee_id: u64, day: Date) -> Zone {
    assigned
        .iter()
        .filter(|one| one.employee_id == employee_id && one.holds_on(day))
        .find_map(|one| sites.iter().find(|site| site.id == one.site_id))
        .map_or(Zone::fallback(), |site| site.details.zone)
}
