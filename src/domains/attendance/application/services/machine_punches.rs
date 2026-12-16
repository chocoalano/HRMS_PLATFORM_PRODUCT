//! What attendance machines record: an exported log uploaded by hand, or what an adapter sends.

use std::collections::BTreeMap;

use laravel::db;
use laravel::str;
use laravel::time::{Timestamp, ToSpan};

use super::record_punch::announce;
use super::review_requests;
use crate::domains::attendance::application::commands::MachineSettings;
use crate::domains::attendance::application::ports::{Directory as _, Journal, Outreach, Ports};
use crate::domains::attendance::domain::repositories::{
    CorrectionRepository, MachineRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, Connection, Direction, LOG_DAYS, Machine, MachineRefusal, Placed, Punch, Push, Reading,
    ReadingFault, Review, Site, Source, Tap, Verdict, holder, is_serial, machine_reviews, networks, place,
};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

#[derive(Default)]
pub struct Taken {
    pub accepted: u32,
    /// Already brought in before.
    pub duplicate: u32,
    /// Taps made again within moments of another.
    pub ignored: u32,
    pub rejected: Vec<(usize, ReadingFault)>,
}

pub(super) async fn record(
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

pub(super) async fn open_site(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Option<Site>> {
    let sites = ports.sites().sites(scope).await?;

    Ok(sites.into_iter().find(|site| site.id == id && !site.archived))
}

/// How the machine is to send on its own, when a serial was given.
fn push_of(settings: &MachineSettings) -> Result<Option<Push>, MachineRefusal> {
    let serial = settings.serial.trim();
    if serial.is_empty() {
        return Ok(None);
    }
    if !is_serial(serial) {
        return Err(MachineRefusal::BadSerial);
    }
    if networks(&settings.networks).is_none() {
        return Err(MachineRefusal::BadNetworks);
    }

    Ok(Some(Push {
        serial: serial.to_owned(),
        networks: settings.networks.trim().to_owned(),
        reads_status: settings.reads_status,
        stamp: None,
        unknown_pins: Vec::new(),
        clock_set_at: None,
        resend: false,
    }))
}

/// Whether another machine, of this company or any other, holds the serial.
async fn held(ports: &impl Ports, tenant: &Tenant, serial: &str, except: u64) -> laravel::Result<bool> {
    let Some((owner, machine_id)) = ports.directory().owner(serial).await? else {
        return Ok(false);
    };
    if owner.id != tenant.id {
        return Ok(true);
    }
    let holder = ports.machines().find(TenantScope::of(tenant), machine_id).await?;

    Ok(holder.is_some_and(|machine| {
        machine.id != except && !machine.archived && machine.push.is_some_and(|push| push.serial == serial)
    }))
}

/// A new machine with the secret its adapter signs with, which is shown only now.
pub async fn register(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    name: &str,
    site_id: u64,
    settings: &MachineSettings,
) -> laravel::Result<Result<Machine, MachineRefusal>> {
    let scope = TenantScope::of(tenant);
    let push = match push_of(settings) {
        Ok(push) => push,
        Err(refusal) => return Ok(Err(refusal)),
    };
    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        if open_site(ports, scope, site_id).await?.is_none() {
            return Ok(Err(MachineRefusal::UnknownSite));
        }
        if let Some(push) = &push
            && held(ports, tenant, &push.serial, 0).await?
        {
            return Ok(Err(MachineRefusal::SerialTaken));
        }
        let machine = Machine {
            id: 0,
            name: name.trim().to_owned(),
            site_id,
            secret: str::random(48),
            last_seen_at: None,
            archived: false,
            push: push.clone(),
        };
        let machine = ports.machines().add(scope, machine).await?;
        let subject = format!("machine:{}", machine.id);
        let meta = serde_json::json!({ "site_id": site_id, "serial": machine.push.as_ref().map(|push| &push.serial) });
        record(ports, tenant, Some(actor), AuditAction::MachineAdded, subject, meta).await?;
        if let Some(push) = &push {
            // Another company entered it in the same moment: nothing of this one is kept.
            let claimed = ports.directory().claim(tenant, machine.id, &push.serial).await?;
            laravel::abort_unless(claimed, 409)?;
        }

        Ok(Ok(machine))
    })
    .await
}

/// Changes how a machine sends on its own. False when there is no such machine.
pub async fn configure(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    settings: &MachineSettings,
) -> laravel::Result<Result<bool, MachineRefusal>> {
    let scope = TenantScope::of(tenant);
    let push = match push_of(settings) {
        Ok(push) => push,
        Err(refusal) => return Ok(Err(refusal)),
    };
    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let found = ports.machines().find(scope, id).await?;
        let Some(machine) = found.filter(|machine| !machine.archived) else {
            return Ok(Ok(false));
        };
        if let Some(push) = &push
            && held(ports, tenant, &push.serial, id).await?
        {
            return Ok(Err(MachineRefusal::SerialTaken));
        }
        ports.machines().set_push(scope, id, push.as_ref()).await?;
        let serial = push.as_ref().map(|push| push.serial.as_str());
        let changed = machine.push.as_ref().map(|push| push.serial.as_str()) != serial;
        if changed {
            // Another device counts its log its own way.
            ports.machines().resend(scope, id, false).await?;
        }
        let subject = format!("machine:{id}");
        let meta = serde_json::json!({
            "serial": serial,
            "networks": push.as_ref().map(|push| &push.networks),
            "reads_status": push.as_ref().is_some_and(|push| push.reads_status),
        });
        record(ports, tenant, Some(actor), AuditAction::MachineChanged, subject, meta).await?;
        if changed {
            ports.directory().release(tenant, id).await?;
        }
        // Claimed again even when unchanged, so that saving puts right a serial the central list lost.
        if let Some(serial) = serial {
            let claimed = ports.directory().claim(tenant, id, serial).await?;
            laravel::abort_unless(claimed, 409)?;
        }

        Ok(Ok(true))
    })
    .await
}

/// Asks a machine that sends on its own for its log from the start.
pub async fn resend(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    db::transaction(async |_| {
        let found = ports.machines().find(scope, id).await?;
        if !found.is_some_and(|machine| !machine.archived && machine.push.is_some()) {
            return Ok(false);
        }
        ports.machines().resend(scope, id, true).await?;
        let subject = format!("machine:{id}");
        let meta = serde_json::json!({});
        record(
            ports,
            tenant,
            Some(actor),
            AuditAction::MachineResendAsked,
            subject,
            meta,
        )
        .await?;

        Ok(true)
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
        ports.directory().release(tenant, id).await?;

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

/// Takes what a machine at the site recorded. Each person's taps are read in the order they were
/// made, and each line is judged on its own: one that cannot be taken does not hold back the rest.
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
    let pins = ports.machines().pins(scope).await?;
    let now = laravel::now().timestamp();
    let oldest = now.checked_sub((24 * LOG_DAYS).hours())?;

    let mut taken = Taken::default();
    let mut taps: BTreeMap<u64, Vec<Tap>> = BTreeMap::new();
    for line in lines {
        let reading = match line {
            Ok(reading) => reading,
            Err(rejected) => {
                taken.rejected.push(rejected);
                continue;
            }
        };
        let person = holder(&pins, &reading.pin).and_then(|one| {
            people
                .iter()
                .find(|person| person.id == one.employee_id && !person.has_left)
        });
        let fault = match person {
            None => Some(ReadingFault::UnknownPin),
            Some(_) if reading.at > ahead(now) => Some(ReadingFault::Future),
            Some(_) if reading.at < oldest => Some(ReadingFault::TooOld),
            Some(person) => {
                taps.entry(person.id).or_default().push(Tap {
                    line: reading.line,
                    at: reading.at,
                    direction: reading.direction,
                });
                None
            }
        };
        if let Some(fault) = fault {
            taken.rejected.push((reading.line, fault));
        }
    }

    for (employee_id, theirs) in taps {
        let Some(person) = people.iter().find(|person| person.id == employee_id) else {
            continue;
        };
        let pin = pins
            .iter()
            .find(|one| one.employee_id == employee_id)
            .map_or_else(String::new, |one| one.pin.clone());
        let one = of_person(ports, tenant, actor, &site, person, &pin, theirs, now).await?;
        taken.accepted += one.accepted;
        taken.duplicate += one.duplicate;
        taken.ignored += one.ignored;
        taken.rejected.extend(one.rejected);
    }
    taken.rejected.sort_by_key(|(line, _)| *line);

    Ok(Ok(taken))
}

/// A machine's clock a few minutes fast is still believed.
fn ahead(now: Timestamp) -> Timestamp {
    now.checked_add(5.minutes()).unwrap_or(now)
}

/// One person's taps, written down together so that each is judged against the others.
#[allow(clippy::too_many_arguments)]
async fn of_person(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    site: &Site,
    person: &Person,
    pin: &str,
    taps: Vec<Tap>,
    now: Timestamp,
) -> laravel::Result<Taken> {
    let scope = TenantScope::of(tenant);
    let zone = site.details.zone;
    let (Some(first), Some(last)) = (taps.iter().map(|tap| tap.at).min(), taps.iter().map(|tap| tap.at).max()) else {
        return Ok(Taken::default());
    };

    db::transaction(async |_| {
        ports.punches().lock(scope, person.id).await?;
        let from = zone.date(first).checked_sub(2.days())?;
        let to = zone.date(last).checked_add(1.day())?;
        let entries = ports.rosters().entries_of(scope, person.id, from, to).await?;
        let recorded = ports.punches().of(scope, person.id, from, to).await?;
        let corrections = ports.corrections().of(scope, person.id, from, to).await?;

        let mut taken = Taken::default();
        let mut placed: Vec<(Timestamp, Placed)> = Vec::new();
        for (tap, verdict) in place(taps.clone(), &entries, &recorded, &corrections, zone)? {
            match verdict {
                Verdict::Duplicate => taken.duplicate += 1,
                Verdict::Ignored => taken.ignored += 1,
                Verdict::AlreadyIn => taken.rejected.push((tap.line, ReadingFault::AlreadyIn)),
                Verdict::Take(one) => placed.push((tap.at, one)),
            }
        }
        let (reviews, released) = machine_reviews(&recorded, &placed);

        for (&(at, one), review) in placed.iter().zip(reviews) {
            let punch = punch(person, site, pin, at, one, review, now);
            let punch = ports.punches().add(scope, punch).await?;
            announce(ports, tenant, actor, person, &punch).await?;
            taken.accepted += 1;
        }
        for id in released {
            if ports.punches().release(scope, id).await? {
                let (key, _) = review_requests::flagged(id, &person.name, zone.date(now));
                ports.outreach().settled(tenant, &key).await?;
                let subject = format!("employee:{}", person.id);
                let meta = serde_json::json!({ "punch_id": id });
                record(ports, tenant, actor, AuditAction::PunchReleased, subject, meta).await?;
            }
        }

        Ok(taken)
    })
    .await
}

fn punch(person: &Person, site: &Site, pin: &str, at: Timestamp, one: Placed, review: Review, now: Timestamp) -> Punch {
    let way = if one.direction == Direction::In { "i" } else { "o" };

    Punch {
        id: 0,
        employee_id: person.id,
        direction: one.direction,
        source: Source::Machine,
        received_at: at,
        arrived_at: now,
        device_at: Some(at),
        work_date: one.work_date,
        roster_entry_id: one.entry_id,
        site_id: site.id,
        point: site.details.point,
        accuracy_m: None,
        distance_m: 0,
        outside: false,
        unscheduled: one.entry_id.is_none(),
        low_accuracy: false,
        mocked: false,
        connection: Connection::default(),
        on_network: None,
        kiosk_id: None,
        face: None,
        reason: None,
        review,
        selfie_path: None,
        // The same line brought in again is the same punch.
        client_key: format!("m:{pin}:{}:{way}", at.as_second()),
    }
}
