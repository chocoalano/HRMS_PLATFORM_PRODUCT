//! Machines that send on their own. Such a machine signs nothing: it is heard because its serial
//! number was entered, and, where that was said, because it calls from the right network.

use std::collections::HashMap;
use std::net::IpAddr;

use laravel::time::ToSpan;

use super::machine_punches;
use crate::domains::attendance::application::ports::Ports;
use crate::domains::attendance::domain::repositories::MachineRepository;
use crate::domains::attendance::domain::{
    MachineCommand, MachineProtocolAdapter, MachineRefusal, Push, ReadingFault, Site, admits, remember_pins,
};
use crate::shared::tenancy::{Tenant, TenantScope};

/// What a machine is calling about.
pub enum Call<'a> {
    /// It has come online and asks what to send.
    Greeting,
    /// A table it sends, with its own count of how far that reaches.
    Table {
        name: &'a str,
        stamp: Option<&'a str>,
        body: &'a [u8],
    },
    /// It asks whether there is anything to do.
    Poll,
    /// What came of what it was told to do.
    Result,
}

/// A machine that was recognised, and the place it records for.
struct Heard {
    id: u64,
    push: Push,
    site: Site,
}

/// Answers the machine of this company that holds `serial`, or nothing when it may not be heard:
/// retired, at a place that is closed, holding another serial, or calling from elsewhere.
pub async fn answer(
    ports: &impl Ports,
    tenant: &Tenant,
    machine_id: u64,
    serial: &str,
    from: IpAddr,
    call: Call<'_>,
) -> laravel::Result<Option<Result<String, MachineRefusal>>> {
    let Some(heard) = admit(ports, tenant, machine_id, serial, from).await? else {
        return Ok(None);
    };
    let answer = match call {
        Call::Greeting => Ok(greet(ports, tenant, &heard).await?),
        Call::Table { name, stamp, body } => take(ports, tenant, &heard, name, stamp, body).await?,
        Call::Poll => Ok(poll(ports, tenant, &heard).await?),
        Call::Result => Ok(ports.protocol().accepted(None)),
    };

    Ok(Some(answer))
}

async fn admit(
    ports: &impl Ports,
    tenant: &Tenant,
    machine_id: u64,
    serial: &str,
    from: IpAddr,
) -> laravel::Result<Option<Heard>> {
    let scope = TenantScope::of(tenant);
    let Some(machine) = ports.machines().find(scope, machine_id).await? else {
        return Ok(None);
    };
    let Some(push) = machine
        .push
        .filter(|push| !machine.archived && push.serial == serial && admits(&push.networks, from))
    else {
        return Ok(None);
    };
    let Some(site) = machine_punches::open_site(ports, scope, machine.site_id).await? else {
        return Ok(None);
    };
    ports.machines().seen(scope, machine.id).await?;

    Ok(Some(Heard {
        id: machine.id,
        push,
        site,
    }))
}

async fn greet(ports: &impl Ports, tenant: &Tenant, heard: &Heard) -> laravel::Result<String> {
    let push = &heard.push;
    let stamp = push.stamp.as_deref().filter(|_| !push.resend);
    if push.resend {
        ports
            .machines()
            .resend(TenantScope::of(tenant), heard.id, false)
            .await?;
    }

    Ok(ports.protocol().greeting(&push.serial, stamp, heard.site.details.zone))
}

async fn take(
    ports: &impl Ports,
    tenant: &Tenant,
    heard: &Heard,
    table: &str,
    stamp: Option<&str>,
    body: &[u8],
) -> laravel::Result<Result<String, MachineRefusal>> {
    let push = &heard.push;
    let zone = heard.site.details.zone;
    let Some(upload) = ports.protocol().punches(table, body, zone, push.reads_status) else {
        return Ok(Ok(ports.protocol().accepted(None)));
    };
    let pins: HashMap<usize, String> = upload
        .readings
        .iter()
        .flatten()
        .map(|reading| (reading.line, reading.pin.clone()))
        .collect();
    let taken = match machine_punches::take(ports, tenant, None, heard.site.id, upload.readings).await? {
        Ok(taken) => taken,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut unknown = push.unknown_pins.clone();
    let nobodys = taken
        .rejected
        .iter()
        .filter(|(_, fault)| *fault == ReadingFault::UnknownPin)
        .filter_map(|(line, _)| pins.get(line).cloned());
    remember_pins(&mut unknown, nobodys);
    // Its count is only ever a number; anything else is not kept.
    let counted = stamp.filter(|stamp| stamp.len() <= 20 && stamp.bytes().all(|byte| byte.is_ascii_digit()));
    let stamp = counted.or(push.stamp.as_deref());
    ports
        .machines()
        .heard(TenantScope::of(tenant), heard.id, stamp, &unknown)
        .await?;

    Ok(Ok(ports.protocol().accepted(Some(upload.lines))))
}

/// One command at a time: its log again first, then its clock once a day.
async fn poll(ports: &impl Ports, tenant: &Tenant, heard: &Heard) -> laravel::Result<String> {
    if heard.push.resend {
        return Ok(ports.protocol().command(MachineCommand::Resend));
    }
    let now = laravel::now().timestamp();
    let day_ago = now.checked_sub(24.hours())?;
    if heard.push.clock_set_at.is_none_or(|at| at <= day_ago) {
        ports.machines().clock_set(TenantScope::of(tenant), heard.id).await?;
        let local = heard.site.details.zone.local(now);

        return Ok(ports.protocol().command(MachineCommand::SetClock(local)));
    }

    Ok(ports.protocol().accepted(None))
}
