//! What attendance machines record: an exported log uploaded by hand, or what an adapter sends.

use std::collections::HashMap;

use laravel::db;
use laravel::str;
use laravel::time::{Timestamp, ToSpan};

use super::record_punch::announce;
use crate::domains::attendance::application::ports::{Journal, Ports};
use crate::domains::attendance::domain::repositories::{
    CorrectionRepository, MachineRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, Direction, LOG_DAYS, Machine, MachineRefusal, Punch, Punched, Reading, ReadingFault,
    Review, Site, Source, Target, corrected, still_open, target_for_in,
};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

#[derive(Default)]
pub struct Taken {
    pub accepted: u32,
    /// Already brought in before.
    pub duplicate: u32,
    pub rejected: Vec<(usize, ReadingFault)>,
}

enum Outcome {
    Accepted,
    Duplicate,
    Rejected(ReadingFault),
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    subject: String,
    meta: serde_json::Value,
) -> laravel::Result<()> {
    let entry = AuditEntry { action, subject, meta };

    ports.journal().audit(tenant, actor, entry).await
}

async fn open_site(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Option<Site>> {
    let sites = ports.sites().sites(scope).await?;

    Ok(sites.into_iter().find(|site| site.id == id && !site.archived))
}

/// A new machine with the secret its adapter signs with, which is shown only now.
pub async fn register(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    name: &str,
    site_id: u64,
) -> laravel::Result<Result<Machine, MachineRefusal>> {
    let scope = TenantScope::of(tenant);
    db::transaction(async |_| {
        if open_site(ports, scope, site_id).await?.is_none() {
            return Ok(Err(MachineRefusal::UnknownSite));
        }
        let machine = Machine {
            id: 0,
            name: name.trim().to_owned(),
            site_id,
            secret: str::random(48),
            last_seen_at: None,
            archived: false,
        };
        let machine = ports.machines().add(scope, machine).await?;
        let subject = format!("machine:{}", machine.id);
        let meta = serde_json::json!({ "site_id": site_id });
        record(ports, tenant, Some(actor), AuditAction::MachineAdded, subject, meta).await?;

        Ok(Ok(machine))
    })
    .await
}

pub async fn retire(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    db::transaction(async |_| {
        let found = ports.machines().find(scope, id).await?;
        if !found.is_some_and(|machine| !machine.archived) {
            return Ok(false);
        }
        ports.machines().archive(scope, id).await?;
        let subject = format!("machine:{id}");
        let meta = serde_json::json!({});
        record(ports, tenant, Some(actor), AuditAction::MachineArchived, subject, meta).await?;

        Ok(true)
    })
    .await
}

/// Gives someone their PIN, or takes it away when `pin` is empty.
pub async fn set_pin(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_id: u64,
    pin: &str,
) -> laravel::Result<Result<(), MachineRefusal>> {
    let scope = TenantScope::of(tenant);
    let pin = Some(pin.trim()).filter(|pin| !pin.is_empty());
    let people = ports.organization().people().all(scope).await?;
    if !people.iter().any(|person| person.id == employee_id && !person.has_left) {
        return Ok(Err(MachineRefusal::UnknownEmployee));
    }

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let taken = ports.machines().pins(scope).await?;
        if pin.is_some()
            && taken
                .iter()
                .any(|one| Some(one.pin.as_str()) == pin && one.employee_id != employee_id)
        {
            return Ok(Err(MachineRefusal::PinTaken));
        }
        ports.machines().set_pin(scope, employee_id, pin).await?;
        let subject = format!("employee:{employee_id}");
        let meta = serde_json::json!({ "pin": pin });
        record(ports, tenant, Some(actor), AuditAction::PinSet, subject, meta).await?;

        Ok(Ok(()))
    })
    .await
}

/// Takes what a machine at the site recorded, oldest first, each line on its own: one that cannot
/// be taken does not hold back the rest.
pub async fn take(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    site_id: u64,
    lines: Vec<Result<Reading, (usize, ReadingFault)>>,
) -> laravel::Result<Result<Taken, MachineRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(site) = open_site(ports, scope, site_id).await? else {
        return Ok(Err(MachineRefusal::UnknownSite));
    };
    let people = ports.organization().people().all(scope).await?;
    let pins: HashMap<String, u64> = ports
        .machines()
        .pins(scope)
        .await?
        .into_iter()
        .map(|one| (one.pin, one.employee_id))
        .collect();
    let mut taken = Taken::default();
    let mut readings = Vec::new();
    for line in lines {
        match line {
            Ok(reading) => readings.push(reading),
            Err(rejected) => taken.rejected.push(rejected),
        }
    }
    readings.sort_by_key(|reading| reading.at);

    let now = laravel::now().timestamp();
    for reading in readings {
        let person = pins
            .get(&reading.pin)
            .and_then(|id| people.iter().find(|person| person.id == *id && !person.has_left));
        let outcome = match person {
            None => Outcome::Rejected(ReadingFault::UnknownPin),
            Some(_) if reading.at > ahead(now) => Outcome::Rejected(ReadingFault::Future),
            Some(_) if reading.at < now.checked_sub((24 * LOG_DAYS).hours())? => {
                Outcome::Rejected(ReadingFault::TooOld)
            }
            Some(person) => one(ports, tenant, actor, &site, person, &reading, now).await?,
        };
        match outcome {
            Outcome::Accepted => taken.accepted += 1,
            Outcome::Duplicate => taken.duplicate += 1,
            Outcome::Rejected(fault) => taken.rejected.push((reading.line, fault)),
        }
    }
    taken.rejected.sort_by_key(|(line, _)| *line);

    Ok(Ok(taken))
}

/// A machine's clock a few minutes fast is still believed.
fn ahead(now: Timestamp) -> Timestamp {
    now.checked_add(5.minutes()).unwrap_or(now)
}

async fn one(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    site: &Site,
    person: &Person,
    reading: &Reading,
    now: Timestamp,
) -> laravel::Result<Outcome> {
    let scope = TenantScope::of(tenant);
    let zone = site.details.zone;
    let (at, direction) = (reading.at, reading.direction);
    // The same line brought in again is the same punch.
    let key = format!(
        "m:{}:{}:{}",
        reading.pin,
        at.as_second(),
        if direction == Direction::In { "i" } else { "o" }
    );

    db::transaction(async |_| {
        ports.punches().lock(scope, person.id).await?;
        if ports.punches().by_key(scope, person.id, &key).await?.is_some() {
            return Ok(Outcome::Duplicate);
        }
        let day = zone.date(at);
        let (from, to) = (day.checked_sub(2.days())?, day.checked_add(1.day())?);
        let entries = ports.rosters().entries_of(scope, person.id, from, to).await?;
        let punched: Vec<Punched> = ports
            .punches()
            .of(scope, person.id, from, to)
            .await?
            .iter()
            .map(Punched::from)
            .collect();
        let punched = corrected(punched, &ports.corrections().of(scope, person.id, from, to).await?);
        let until: Vec<Punched> = punched.iter().filter(|one| one.at <= at).copied().collect();
        let open = still_open(&until, &entries, at, zone)?;
        // Leaving with no arrival is kept for someone to look at rather than lost.
        let (entry_id, work_date, lone) = match (direction, open) {
            (Direction::In, Some(_)) => return Ok(Outcome::Rejected(ReadingFault::AlreadyIn)),
            (Direction::Out, Some(opened)) => (opened.entry_id, opened.work_date, false),
            (Direction::Out, None) => {
                let entry = entries
                    .iter()
                    .find(|entry| entry.work_date == day && entry.hours.is_some());

                (entry.map(|entry| entry.id), day, true)
            }
            (Direction::In, None) => match target_for_in(&entries, &punched, at, zone)? {
                Target::Shift { entry_id, work_date } => (Some(entry_id), work_date, false),
                Target::Unscheduled { work_date } => (None, work_date, false),
                Target::TooEarly { .. } => (None, day, false),
            },
        };
        let unscheduled = entry_id.is_none();
        let punch = Punch {
            id: 0,
            employee_id: person.id,
            direction,
            source: Source::Machine,
            received_at: at,
            arrived_at: now,
            device_at: Some(at),
            work_date,
            roster_entry_id: entry_id,
            site_id: site.id,
            point: site.details.point,
            accuracy_m: None,
            distance_m: 0,
            outside: false,
            unscheduled,
            low_accuracy: false,
            mocked: false,
            reason: None,
            review: if unscheduled || lone {
                Review::Pending
            } else {
                Review::None
            },
            selfie_path: None,
            client_key: key.clone(),
        };
        let punch = ports.punches().add(scope, punch).await?;
        announce(ports, tenant, actor, person, &punch).await?;

        Ok(Outcome::Accepted)
    })
    .await
}
