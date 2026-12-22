//! Clocking in and out. The server says when it was and what it counts for.

use laravel::db;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use crate::domains::attendance::application::commands::ClockCommand;
use crate::domains::attendance::application::ports::{Journal, Ports, PrivateFiles};
use crate::domains::attendance::application::services::review_requests;
use crate::domains::attendance::domain::repositories::{
    CorrectionRepository, PunchRepository, RosterRepository, SiteRepository,
};
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, CLOCKED_IN, CLOCKED_OUT, DEBOUNCE_SECONDS, Direction, EXCEPTION, LOW_ACCURACY_M,
    NetworkRule, Punch, PunchRefusal, Punched, Review, Source, Target, after_the_days_work, clock_of, corrected, judge,
    kept_time, on_network, still_open, target_for_in,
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

    record(ports, tenant, Some(actor), &person, command).await
}

/// Keeps a punch for someone, whoever made it: they at a browser or phone, or a kiosk for them.
pub(super) async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    person: &Person,
    command: ClockCommand,
) -> Outcome {
    let scope = TenantScope::of(tenant);
    let kiosk = command.kiosk.clone();
    let auto = kiosk.as_ref().is_some_and(|kiosk| kiosk.auto_direction);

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
            .filter(|one| kiosk.as_ref().is_none_or(|kiosk| kiosk.site_id == one.site_id))
            .filter_map(|one| {
                let site = sites.iter().find(|site| site.id == one.site_id && !site.archived)?;
                let day = site.details.zone.date(at);
                let serves = if auto {
                    one.serves(Direction::In, day) || one.serves(Direction::Out, day)
                } else {
                    one.serves(command.direction, day)
                };

                serves.then_some((site, one.flexible))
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
        // Where one kept offline was sent from says nothing of where it was made.
        let network = &judged.site.details.network;
        let on_network = if offline || judged.flexible {
            None
        } else {
            let company = ports.sites().company_networks(scope).await?;

            on_network(&company, network, &command.connection)
        };
        let off_network = on_network == Some(false);
        let blocked = off_network && network.rule == NetworkRule::Block;
        let refused = || PunchRefusal::OffNetwork {
            site: judged.site.details.name.clone(),
            blocked,
        };
        // No reason helps at a blocking site, so say that before asking for one.
        if blocked {
            return Ok(Err(refused()));
        }
        if judged.outside && reason.is_none() && !offline {
            return Ok(Err(PunchRefusal::Outside {
                site: judged.site.details.name.clone(),
                distance_m: judged.distance_m,
                radius_m: judged.site.details.radius_m,
            }));
        }

        // A kiosk cannot ask for one: a punch there is looked at instead.
        if off_network && reason.is_none() && kiosk.is_none() {
            return Ok(Err(refused()));
        }

        let zone = judged.site.details.zone;
        let today = zone.date(at);
        let (from, to) = (today.checked_sub(2.days())?, today.checked_add(1.day())?);
        let entries = ports.rosters().entries_of(scope, person.id, from, to).await?;
        let recorded = ports.punches().of(scope, person.id, from, to).await?;
        // Left to the server, a second tap moments later is the first one made twice, not the way back.
        if auto && let Some(last) = just_made(&recorded, at) {
            return Ok(Ok(last.clone()));
        }
        let punched: Vec<Punched> = recorded.iter().map(Punched::from).collect();
        let punched = corrected(punched, &ports.corrections().of(scope, person.id, from, to).await?);
        let until: Vec<Punched> = punched.iter().filter(|one| one.at <= at).copied().collect();
        // Left to the server, a session opened after the day's work is not closed on a later day.
        let open = still_open(&until, &entries, at, zone)?
            .filter(|opened| !(auto && opened.work_date != today && after_the_days_work(opened, &until)));
        let direction = match (auto, &open) {
            (true, Some(_)) => Direction::Out,
            (true, None) => Direction::In,
            _ => command.direction,
        };
        let (entry_id, work_date) = match (direction, open) {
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
        let unsure_face = kiosk.as_ref().is_some_and(|kiosk| kiosk.face.status.needs_review());
        let waits =
            offline || judged.outside || off_network || unscheduled || low_accuracy || command.mocked || unsure_face;
        let selfie_path = ports.files().keep(tenant, "selfies", &command.selfie).await?;
        let punch = Punch {
            id: 0,
            employee_id: person.id,
            direction,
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
            connection: command.connection.clone(),
            on_network,
            kiosk_id: kiosk.as_ref().map(|kiosk| kiosk.kiosk_id),
            face: kiosk.as_ref().map(|kiosk| kiosk.face),
            reason: reason.map(str::to_owned),
            review: if waits { Review::Pending } else { Review::None },
            selfie_path: Some(selfie_path),
            client_key: command.client_key.clone(),
        };
        let punch = ports.punches().add(scope, punch).await?;

        announce(ports, tenant, actor, person, &punch).await?;

        Ok(Ok(punch))
    })
    .await
}

fn just_made(recorded: &[Punch], at: Timestamp) -> Option<&Punch> {
    recorded
        .iter()
        .filter(|punch| punch.review != Review::Rejected)
        .filter(|punch| punch.received_at.as_second().abs_diff(at.as_second()) <= DEBOUNCE_SECONDS.unsigned_abs())
        .max_by_key(|punch| punch.received_at)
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
        "on_network": punch.on_network,
        "kiosk_id": punch.kiosk_id,
        "face": punch.face.map(|face| face.status),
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
        let (key, title) = review_requests::flagged(punch.id, &person.name, punch.work_date);
        let asked_by = actor.map_or("", |actor| actor.sub.as_str());
        if !punch.awaits_departure(laravel::now().timestamp()) {
            review_requests::tell_deciders(ports, tenant, person.id, None, asked_by, &key, &title).await?;
        }
        ports
            .journal()
            .publish(tenant, actor, EXCEPTION, &subject, payload)
            .await?;
    }

    Ok(())
}
