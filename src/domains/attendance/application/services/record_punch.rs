//! Clocking in and out. The server says when it was and what it counts for.

use laravel::db;
use laravel::time::ToSpan;
use serde_json::json;

use crate::domains::attendance::application::commands::ClockCommand;
use crate::domains::attendance::application::ports::{Journal, Ports, PrivateFiles};
use crate::domains::attendance::application::services::review_requests;
use crate::domains::attendance::domain::repositories::{
    CorrectionRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, CLOCKED_IN, CLOCKED_OUT, Direction, EXCEPTION, LOW_ACCURACY_M, Punch, PunchRefusal,
    Punched, Review, Source, Target, clock_of, corrected, judge, kept_time, still_open, target_for_in,
};
use crate::domains::organization::{Person, manage_delegations};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Outcome = laravel::Result<Result<Punch, PunchRefusal>>;

pub async fn clock(ports: &impl Ports, tenant: &Tenant, actor: &User, command: ClockCommand) -> Outcome {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(PunchRefusal::NotEmployee));
    };

    db::transaction(async |_| {
        ports.punches().lock(scope, person.id).await?;
        if let Some(punch) = ports.punches().by_key(scope, person.id, &command.client_key).await? {
            return Ok(Ok(punch));
        }

        let now = laravel::now().timestamp();
        let offline = command.source == Source::Offline;
        let at = match offline.then(|| kept_time(command.device_at, now)) {
            Some(Ok(at)) => at,
            Some(Err(refusal)) => return Ok(Err(refusal)),
            None => now,
        };
        let sites = ports.sites().sites(scope).await?;
        let places: Vec<_> = ports
            .sites()
            .assignments(scope)
            .await?
            .into_iter()
            .filter(|one| one.employee_id == person.id)
            .filter_map(|one| {
                let site = sites.iter().find(|site| site.id == one.site_id && !site.archived)?;

                one.serves(command.direction, site.details.zone.date(at))
                    .then_some((site, one.flexible))
            })
            .collect();
        let Some(judged) = judge(&places, command.point) else {
            return Ok(Err(PunchRefusal::NoSite));
        };
        let reason = command
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|reason| !reason.is_empty());
        if judged.outside && reason.is_none() && !offline {
            return Ok(Err(PunchRefusal::Outside {
                site: judged.site.details.name.clone(),
                distance_m: judged.distance_m,
                radius_m: judged.site.details.radius_m,
            }));
        }

        let zone = judged.site.details.zone;
        let today = zone.date(at);
        let (from, to) = (today.checked_sub(2.days())?, today.checked_add(1.day())?);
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
        let (entry_id, work_date) = match (command.direction, open) {
            (Direction::In, Some(_)) => return Ok(Err(PunchRefusal::AlreadyIn)),
            (Direction::Out, None) => return Ok(Err(PunchRefusal::NotIn)),
            (Direction::Out, Some(opened)) => (opened.entry_id, opened.work_date),
            (Direction::In, None) => match target_for_in(&entries, &punched, at, zone)? {
                Target::Shift { entry_id, work_date } => (Some(entry_id), work_date),
                Target::Unscheduled { work_date } => (None, work_date),
                Target::TooEarly { opens } => {
                    let opens = zone.local(opens);
                    let minute = u16::from(opens.hour().unsigned_abs()) * 60 + u16::from(opens.minute().unsigned_abs());

                    return Ok(Err(PunchRefusal::TooEarly {
                        opens: clock_of(minute),
                    }));
                }
            },
        };

        let unscheduled = entry_id.is_none();
        let low_accuracy = command.accuracy_m.is_some_and(|metres| metres > LOW_ACCURACY_M);
        let waits = offline || judged.outside || unscheduled || low_accuracy || command.mocked;
        let selfie_path = ports.files().keep(tenant, "selfies", &command.selfie).await?;
        let punch = Punch {
            id: 0,
            employee_id: person.id,
            direction: command.direction,
            source: command.source,
            received_at: at,
            arrived_at: now,
            device_at: command.device_at,
            work_date,
            roster_entry_id: entry_id,
            site_id: judged.site.id,
            point: command.point,
            accuracy_m: command.accuracy_m,
            distance_m: judged.distance_m,
            outside: judged.outside,
            unscheduled,
            low_accuracy,
            mocked: command.mocked,
            reason: reason.map(str::to_owned),
            review: if waits { Review::Pending } else { Review::None },
            selfie_path: Some(selfie_path),
            client_key: command.client_key.clone(),
        };
        let punch = ports.punches().add(scope, punch).await?;

        announce(ports, tenant, Some(actor), &person, &punch).await?;

        Ok(Ok(punch))
    })
    .await
}

/// What follows a new punch: the audit entry, the platform's events, and whoever should look at it.
pub(super) async fn announce(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    person: &Person,
    punch: &Punch,
) -> laravel::Result<()> {
    let (action, event) = match punch.direction {
        Direction::In => (AuditAction::ClockedIn, CLOCKED_IN),
        Direction::Out => (AuditAction::ClockedOut, CLOCKED_OUT),
    };
    let subject = format!("employee:{}", person.id);
    let payload = json!({
        "punch_id": punch.id,
        "employee_id": person.id,
        "work_date": punch.work_date.to_string(),
        "outside": punch.outside,
        "unscheduled": punch.unscheduled,
        "low_accuracy": punch.low_accuracy,
        "mocked": punch.mocked,
    });
    let entry = AuditEntry {
        action,
        subject: subject.clone(),
        meta: payload.clone(),
    };
    ports.journal().audit(tenant, actor, entry).await?;
    ports
        .journal()
        .publish(tenant, actor, event, &subject, payload.clone())
        .await?;
    if punch.review == Review::Pending {
        let key = format!("attendance:punch:{}", punch.id);
        let title = format!(
            "Absen {} tanggal {} perlu ditinjau.",
            person.name,
            punch.work_date.strftime("%d/%m/%Y")
        );
        let asked_by = actor.map_or("", |actor| actor.sub.as_str());
        review_requests::tell_deciders(ports, tenant, person.id, None, asked_by, &key, &title).await?;
        ports
            .journal()
            .publish(tenant, actor, EXCEPTION, &subject, payload)
            .await?;
    }

    Ok(())
}
