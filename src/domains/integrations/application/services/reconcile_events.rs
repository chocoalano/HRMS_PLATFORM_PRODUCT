//! Matching what HRMS published and sent against what the subscribers received: a run that finds the
//! deliveries that were never made and makes them, a run against the list of event ids a subscriber
//! gives, and sending what the subscriber lacks again. Only a person who manages integrations over
//! the whole company does any of it.

use std::collections::BTreeSet;

use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::domains::integrations::application::ports::{Journal, Operators, PublishedEvents, ReconciliationPorts};
use crate::domains::integrations::domain::repositories::{
    ReconciliationRepository, SubscriptionRepository, WebhookRepository,
};
use crate::domains::integrations::domain::retention::RECONCILIATION_REACH_DAYS;
use crate::domains::integrations::domain::subscription::Subscription;
use crate::domains::integrations::domain::{
    AuditAction, AuditEntry, Kind, ListRefusal, ListRow, MAX_BYTES, MAX_IDS, NewRun, ReconciliationRefusal, Resent,
    Run, WebhookStatus, Window, compare, made_for, owed, parse_ids,
};
use crate::shared::auth::User;
use crate::shared::events::OutboxEvent;
use crate::shared::files::spreadsheet::{self, TableCell};
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, ReconciliationRefusal>>;

/// Runs a page lists.
const LISTED: u64 = 100;

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// Looks for the deliveries that were never made, in the window, for every subscription that is on,
/// and makes them.
pub async fn internal(
    ports: &impl ReconciliationPorts,
    tenant: &Tenant,
    actor: &User,
    from: Timestamp,
    to: Timestamp,
) -> Done<Run> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(ReconciliationRefusal::NotAllowed));
    }
    let Some(window) = Window::new(from, to) else {
        return Ok(Err(ReconciliationRefusal::BadWindow));
    };
    // Deliveries that were accepted or set aside are let go of after a time; what they leave is not "never made".
    if window.from < laravel::now().timestamp() - (RECONCILIATION_REACH_DAYS * 24).hours() {
        return Ok(Err(ReconciliationRefusal::BeyondRetention));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(events) = published(ports, scope, &window).await? else {
            return Ok(Err(ReconciliationRefusal::WindowTooLarge));
        };
        let (mut owing, mut orphans, mut recreated) = (0, 0, 0);
        let mut lost = BTreeSet::new();
        for subscription in ports.subscriptions().active(scope).await? {
            let owed_events: Vec<&OutboxEvent> = events.iter().filter(|event| owed(&subscription, event)).collect();
            let wanted: Vec<String> = owed_events.iter().map(|event| event.event_id.clone()).collect();
            let held: BTreeSet<String> = ports
                .webhooks()
                .held(scope, subscription.id, &wanted)
                .await?
                .into_iter()
                .map(|held| held.event_id)
                .collect();
            owing += owed_events.len();
            for event in owed_events.into_iter().filter(|event| !held.contains(&event.event_id)) {
                orphans += 1;
                lost.insert(event.event_id.clone());
                if let Some(new) = made_for(&subscription, event)
                    && ports.webhooks().add(scope, &new).await?
                {
                    recreated += 1;
                }
            }
        }
        let new = NewRun {
            kind: Kind::Internal,
            subscription_id: None,
            window,
            operator_sub: actor.sub.clone(),
            published: count(owing),
            received: None,
            matched: count(owing) - orphans,
            missing: orphans,
            unknown: 0,
            duplicates: 0,
            orphans,
            recreated,
            missing_ids: lost.into_iter().collect(),
            unknown_ids: Vec::new(),
        };
        let meta = json!({
            "from": window.from.to_string(),
            "kind": Kind::Internal.as_str(),
            "orphans": orphans,
            "published": new.published,
            "recreated": recreated,
            "to": window.to.to_string(),
        });

        Ok(Ok(written(ports, tenant, actor, scope, &new, meta).await?))
    })
    .await
}

/// Compares what one subscription was owed in the window with the list of event ids its receiver
/// gave. The list is a CSV or xlsx file with one column; nothing of it is kept but what is found.
pub async fn against_list(
    ports: &impl ReconciliationPorts,
    tenant: &Tenant,
    actor: &User,
    subscription_id: u64,
    from: Timestamp,
    to: Timestamp,
    file: &[u8],
) -> Done<Run> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(ReconciliationRefusal::NotAllowed));
    }
    let Some(window) = Window::new(from, to) else {
        return Ok(Err(ReconciliationRefusal::BadWindow));
    };
    let scope = TenantScope::of(tenant);
    let Some(subscription) = ports.subscriptions().find(scope, subscription_id).await? else {
        return Ok(Err(ReconciliationRefusal::UnknownSubscription));
    };
    if !subscription.active {
        return Ok(Err(ReconciliationRefusal::Inactive));
    }
    let received = match read_list(file) {
        Ok(ids) => ids,
        Err(refusal) => return Ok(Err(ReconciliationRefusal::BadList(refusal))),
    };

    laravel::db::transaction(async |_| {
        let Some(events) = published(ports, scope, &window).await? else {
            return Ok(Err(ReconciliationRefusal::WindowTooLarge));
        };
        let wanted: Vec<String> = events
            .iter()
            .filter(|event| owed(&subscription, event))
            .map(|event| event.event_id.clone())
            .collect();
        let outcome = compare(&wanted, &received);
        let new = NewRun {
            kind: Kind::List,
            subscription_id: Some(subscription.id),
            window,
            operator_sub: actor.sub.clone(),
            published: count(wanted.len()),
            received: Some(count(received.len())),
            matched: count(outcome.both.len()),
            missing: count(outcome.missing.len()),
            unknown: count(outcome.unknown.len()),
            duplicates: count(outcome.duplicates.len()),
            orphans: 0,
            recreated: 0,
            missing_ids: outcome.missing,
            unknown_ids: outcome.unknown,
        };
        let meta = json!({
            "duplicates": new.duplicates,
            "from": window.from.to_string(),
            "kind": Kind::List.as_str(),
            "matched": new.matched,
            "missing": new.missing,
            "published": new.published,
            "received": new.received,
            "subscription": subscription.id,
            "to": window.to.to_string(),
            "unknown": new.unknown,
        });

        Ok(Ok(written(ports, tenant, actor, scope, &new, meta).await?))
    })
    .await
}

/// Sends what a run found missing at the receiver again, once for the run: with the event id and the
/// body it had, so that the subscription still holds one delivery of each, and the receiver takes
/// each event id once.
pub async fn redeliver_missing(
    ports: &impl ReconciliationPorts,
    tenant: &Tenant,
    actor: &User,
    run_id: u64,
) -> Done<Resent> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(ReconciliationRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let Some(run) = ports.runs().find(scope, run_id).await? else {
        return Ok(Err(ReconciliationRefusal::UnknownRun));
    };
    let Some(subscription_id) = run.subscription_id.filter(|_| run.kind == Kind::List) else {
        return Ok(Err(ReconciliationRefusal::NotAListRun));
    };
    let Some(subscription) = ports.subscriptions().find(scope, subscription_id).await? else {
        return Ok(Err(ReconciliationRefusal::UnknownSubscription));
    };
    if !subscription.active {
        return Ok(Err(ReconciliationRefusal::Inactive));
    }

    laravel::db::transaction(async |_| {
        let now = laravel::now().timestamp();
        if !ports.runs().begin_redelivery(scope, run.id, &actor.sub, now).await? {
            return Ok(Err(ReconciliationRefusal::AlreadyRedelivered));
        }
        let done = send_again(ports, scope, &subscription, &run, now).await?;
        ports
            .runs()
            .finish_redelivery(scope, run.id, done.created + done.requeued)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::ReconciliationRedelivered,
            subject: format!("reconciliation_run:{}", run.id),
            meta: json!({
                "created": done.created,
                "requeued": done.requeued,
                "skipped": done.skipped,
                "subscription": subscription.id,
                "waiting": done.waiting,
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(done))
    })
    .await
}

/// The newest runs first.
pub async fn runs(ports: &impl ReconciliationPorts, tenant: &Tenant, actor: &User) -> Done<Vec<Run>> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(ReconciliationRefusal::NotAllowed));
    }

    Ok(Ok(ports.runs().recent(TenantScope::of(tenant), LISTED).await?))
}

pub async fn run(ports: &impl ReconciliationPorts, tenant: &Tenant, actor: &User, id: u64) -> Done<Run> {
    if !ports.operators().may_manage(tenant, actor).await? {
        return Ok(Err(ReconciliationRefusal::NotAllowed));
    }

    Ok(ports
        .runs()
        .find(TenantScope::of(tenant), id)
        .await?
        .ok_or(ReconciliationRefusal::UnknownRun))
}

/// The events of the window, or `None` when there are more than a run takes.
async fn published(
    ports: &impl ReconciliationPorts,
    scope: TenantScope,
    window: &Window,
) -> laravel::Result<Option<Vec<OutboxEvent>>> {
    let events = ports.events().between(scope, window, MAX_IDS as u64 + 1).await?;

    Ok((events.len() <= MAX_IDS).then_some(events))
}

/// Writes the run and says so in the trail, in the transaction that made what it found.
async fn written(
    ports: &impl ReconciliationPorts,
    tenant: &Tenant,
    actor: &User,
    scope: TenantScope,
    new: &NewRun,
    meta: Value,
) -> laravel::Result<Run> {
    let id = ports.runs().add(scope, new).await?;
    let entry = AuditEntry {
        action: AuditAction::ReconciliationRun,
        subject: format!("reconciliation_run:{id}"),
        meta,
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    ports
        .runs()
        .find(scope, id)
        .await?
        .ok_or_else(|| laravel::Error::msg("the run that was just written is gone"))
}

/// What becomes of each event the receiver lacks.
async fn send_again(
    ports: &impl ReconciliationPorts,
    scope: TenantScope,
    subscription: &Subscription,
    run: &Run,
    now: Timestamp,
) -> laravel::Result<Resent> {
    let held = ports.webhooks().held(scope, subscription.id, &run.missing_ids).await?;
    let lost: Vec<String> = run
        .missing_ids
        .iter()
        .filter(|id| !held.iter().any(|held| &held.event_id == *id))
        .cloned()
        .collect();
    let events = ports.events().by_ids(scope, &lost).await?;
    let mut done = Resent::default();
    for id in &run.missing_ids {
        if let Some(held) = held.iter().find(|held| &held.event_id == id) {
            match held.status {
                WebhookStatus::Pending => done.waiting += 1,
                WebhookStatus::Discarded => done.skipped += 1,
                WebhookStatus::Accepted | WebhookStatus::Failed => {
                    if ports.webhooks().redeliver(scope, held.id, now).await? {
                        done.requeued += 1;
                    } else {
                        done.waiting += 1;
                    }
                }
            }
            continue;
        }
        let made = match events.iter().find(|event| &event.event_id == id) {
            Some(event) => match made_for(subscription, event) {
                Some(new) => ports.webhooks().add(scope, &new).await?,
                None => false,
            },
            None => false,
        };
        if made {
            done.created += 1;
        } else {
            done.skipped += 1;
        }
    }

    Ok(done)
}

/// The ids of a file, or why it was not taken.
fn read_list(file: &[u8]) -> Result<Vec<String>, ListRefusal> {
    if file.len() > MAX_BYTES {
        return Err(ListRefusal::TooLarge);
    }
    // One row more than the ids and the header: enough to tell that there are too many.
    let table =
        spreadsheet::read_table(file, MAX_IDS + 2).map_err(|error| ListRefusal::Unreadable(error.to_string()))?;
    let rows: Vec<ListRow> = table
        .into_iter()
        .map(|row| ListRow {
            number: row.number,
            cells: row
                .cells
                .into_iter()
                .map(|cell| match cell {
                    TableCell::Text(text) => text,
                    TableCell::Moment(_) => "(tanggal)".to_owned(),
                })
                .collect(),
        })
        .collect();

    parse_ids(&rows)
}
