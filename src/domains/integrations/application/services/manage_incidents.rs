//! The incidents support keeps about the connections: opened by a person or, when the queue of
//! failed items has grown, by the system; taken up, mitigated, and resolved; and watched against the
//! targets of the service level, if the client has agreed to any. Only a person who manages
//! integrations over the whole company does any of it by hand.

use std::collections::HashMap;

use laravel::time::Timestamp;
use serde_json::json;

use crate::domains::integrations::application::commands::IncidentDraft;
use crate::domains::integrations::application::ports::{Bell, FailedItems, IncidentPorts, Journal, Operators, People};
use crate::domains::integrations::domain::incident::{
    DEAD_LETTERS_KEY, INCIDENTS_LISTED, Incident, IncidentKind, IncidentStatus, NOTE_MAX, NewIncident, REFERENCE_MAX,
    Severity, TARGET_MAX_MINUTES, TITLE_MAX, Targets, Tracked, clock, dead_letter_title, dead_letters_over_threshold,
    text_within,
};
use crate::domains::integrations::domain::repositories::IncidentRepository;
use crate::domains::integrations::domain::{AuditAction, AuditEntry, IncidentRefusal};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, IncidentRefusal>>;

/// What one pass of the watch did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    /// The incident the queue of failed items opened, if it opened one.
    pub opened: Option<u64>,
    /// Halves of a clock found overrun, whose managers were told.
    pub overrun: u32,
}

fn respond_key(id: u64) -> String {
    format!("incident:{id}:respond")
}

fn restore_key(id: u64) -> String {
    format!("incident:{id}:restore")
}

fn subject(id: u64) -> String {
    format!("support_incident:{id}")
}

async fn allowed(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User) -> laravel::Result<bool> {
    ports.operators().may_manage(tenant, actor).await
}

/// Opens an incident by hand.
pub async fn open(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User, draft: IncidentDraft) -> Done<Incident> {
    if !allowed(ports, tenant, actor).await? {
        return Ok(Err(IncidentRefusal::NotAllowed));
    }
    let Some(title) = text_within(&draft.title, TITLE_MAX) else {
        return Ok(Err(IncidentRefusal::BadTitle));
    };
    let reference = match draft.reference {
        Some(mut reference) => {
            let Some(id) = text_within(&reference.id, REFERENCE_MAX) else {
                return Ok(Err(IncidentRefusal::BadReference));
            };
            reference.id = id;
            Some(reference)
        }
        None => None,
    };
    let scope = TenantScope::of(tenant);
    let new = NewIncident {
        kind: IncidentKind::Manual,
        severity: draft.severity,
        title,
        reference,
        opened_by_sub: Some(actor.sub.clone()),
        auto_key: None,
        opened_at: laravel::now().timestamp(),
    };

    laravel::db::transaction(async |_| {
        let id = ports.incidents().add(scope, &new).await?;
        written(
            ports,
            tenant,
            Some(actor),
            AuditAction::IncidentOpened,
            id,
            json!({
                "automatic": false,
                "kind": new.kind.as_str(),
                "severity": new.severity.as_str(),
            }),
        )
        .await?;

        found(ports, scope, id).await.map(Ok)
    })
    .await
}

/// How an incident is moved on.
enum Step<'a> {
    Acknowledge,
    Mitigate(&'a str),
    Resolve(&'a str),
}

/// Says that somebody has taken the incident up. Only an incident that is open can be.
pub async fn acknowledge(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User, id: u64) -> Done<Incident> {
    moved(ports, tenant, actor, id, Step::Acknowledge).await
}

/// Says what was done to hold the trouble back. An incident that is open or taken up can be.
pub async fn mitigate(
    ports: &impl IncidentPorts,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    note: &str,
) -> Done<Incident> {
    let Some(note) = text_within(note, NOTE_MAX) else {
        return Ok(Err(IncidentRefusal::BadNote));
    };

    moved(ports, tenant, actor, id, Step::Mitigate(&note)).await
}

/// Closes the incident with what ended it. Any incident that is not resolved yet can be.
pub async fn resolve(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User, id: u64, note: &str) -> Done<Incident> {
    let Some(note) = text_within(note, NOTE_MAX) else {
        return Ok(Err(IncidentRefusal::BadNote));
    };

    moved(ports, tenant, actor, id, Step::Resolve(&note)).await
}

/// Moves the incident on, and writes it down in the transaction that moved it.
async fn moved(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User, id: u64, step: Step<'_>) -> Done<Incident> {
    if !allowed(ports, tenant, actor).await? {
        return Ok(Err(IncidentRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let Some(before) = ports.incidents().find(scope, id).await? else {
        return Ok(Err(IncidentRefusal::UnknownIncident));
    };
    let action = match step {
        Step::Acknowledge => AuditAction::IncidentAcknowledged,
        Step::Mitigate(_) => AuditAction::IncidentMitigated,
        Step::Resolve(_) => AuditAction::IncidentResolved,
    };

    laravel::db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let by = actor.sub.as_str();
        let moved = match step {
            Step::Acknowledge => ports.incidents().acknowledge(scope, id, by, now).await?,
            Step::Mitigate(note) => ports.incidents().mitigate(scope, id, by, note, now).await?,
            Step::Resolve(note) => ports.incidents().resolve(scope, id, by, note, now).await?,
        };
        if !moved {
            return Ok(Err(IncidentRefusal::WrongState));
        }
        let meta = json!({ "severity": before.severity.as_str() });
        written(ports, tenant, Some(actor), action, id, meta).await?;
        // Whoever was told that nobody had answered, or that it was not over, need not be any more.
        ports.bell().settle(tenant, &respond_key(id)).await?;
        if matches!(step, Step::Resolve(_)) {
            ports.bell().settle(tenant, &restore_key(id)).await?;
        }

        found(ports, scope, id).await.map(Ok)
    })
    .await
}

async fn written(
    ports: &impl IncidentPorts,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    id: u64,
    meta: serde_json::Value,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: subject(id),
        meta,
    };

    ports.journal().audit(tenant, actor, entry).await
}

async fn found(ports: &impl IncidentPorts, scope: TenantScope, id: u64) -> laravel::Result<Incident> {
    ports
        .incidents()
        .find(scope, id)
        .await?
        .ok_or_else(|| laravel::Error::msg("the incident that was just written is gone"))
}

/// Agrees on the targets of a severity. A target left out is none; a client that has agreed to
/// nothing has none at all.
pub async fn set_targets(
    ports: &impl IncidentPorts,
    tenant: &Tenant,
    actor: &User,
    severity: Severity,
    targets: Targets,
) -> Done<Targets> {
    if !allowed(ports, tenant, actor).await? {
        return Ok(Err(IncidentRefusal::NotAllowed));
    }
    let within = |value: Option<u32>| value.is_none_or(|minutes| (1..=TARGET_MAX_MINUTES).contains(&minutes));
    if !within(targets.respond_minutes) || !within(targets.restore_minutes) {
        return Ok(Err(IncidentRefusal::BadTarget));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.incidents().set_targets(scope, severity, &targets).await?;
        let entry = AuditEntry {
            action: AuditAction::SlaTargetsSet,
            subject: format!("support_sla:{}", severity.as_str()),
            meta: json!({
                "respond_minutes": targets.respond_minutes,
                "restore_minutes": targets.restore_minutes,
                "severity": severity.as_str(),
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(targets))
    })
    .await
}

/// The newest incidents, each with its clock where targets are set.
pub async fn list(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User) -> Done<Vec<Tracked>> {
    if !allowed(ports, tenant, actor).await? {
        return Ok(Err(IncidentRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let mut tracked = Vec::new();
    for incident in ports.incidents().recent(scope, INCIDENTS_LISTED).await? {
        let targets = ports.incidents().targets(scope, incident.severity).await?;
        tracked.push(Tracked {
            clock: clock(&incident, &targets, now),
            incident,
        });
    }

    Ok(Ok(tracked))
}

/// The names of those who opened, took up, or closed these incidents. An account that is gone has none.
pub async fn names(ports: &impl IncidentPorts, tracked: &[Tracked]) -> laravel::Result<HashMap<String, String>> {
    let mut subs: Vec<String> = tracked
        .iter()
        .flat_map(|one| {
            [
                one.incident.opened_by_sub.clone(),
                one.incident.responded_by_sub.clone(),
                one.incident.resolved_by_sub.clone(),
            ]
        })
        .flatten()
        .collect();
    subs.sort();
    subs.dedup();

    ports.people().names(&subs).await
}

/// What the client agreed to for each severity, in order; none where nothing was agreed.
pub async fn targets(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User) -> Done<Vec<(Severity, Targets)>> {
    if !allowed(ports, tenant, actor).await? {
        return Ok(Err(IncidentRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let mut agreed = Vec::new();
    for severity in Severity::ALL {
        agreed.push((severity, ports.incidents().targets(scope, severity).await?));
    }

    Ok(Ok(agreed))
}

pub async fn show(ports: &impl IncidentPorts, tenant: &Tenant, actor: &User, id: u64) -> Done<Tracked> {
    if !allowed(ports, tenant, actor).await? {
        return Ok(Err(IncidentRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let Some(incident) = ports.incidents().find(scope, id).await? else {
        return Ok(Err(IncidentRefusal::UnknownIncident));
    };
    let targets = ports.incidents().targets(scope, incident.severity).await?;

    Ok(Ok(Tracked {
        clock: clock(&incident, &targets, laravel::now().timestamp()),
        incident,
    }))
}

/// One pass of what the system does by itself, for one tenant: opens the incident that the queue of
/// failed items calls for, and tells the managers of every clock that has run out.
pub async fn watch(ports: &impl IncidentPorts, tenant: &Tenant) -> laravel::Result<Watch> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let opened = open_for_dead_letters(ports, tenant, scope, now).await?;
    let overrun = ring_overrun(ports, tenant, scope, now).await?;

    Ok(Watch { opened, overrun })
}

/// One incident for as long as the queue is full, not one for each pass.
async fn open_for_dead_letters(
    ports: &impl IncidentPorts,
    tenant: &Tenant,
    scope: TenantScope,
    now: Timestamp,
) -> laravel::Result<Option<u64>> {
    let total = ports.failed().total(tenant).await?;
    if !dead_letters_over_threshold(total) || ports.incidents().automatic(scope, DEAD_LETTERS_KEY).await?.is_some() {
        return Ok(None);
    }
    let new = NewIncident {
        kind: IncidentKind::DeadLetters,
        severity: Severity::S3,
        title: dead_letter_title(total),
        reference: None,
        opened_by_sub: None,
        auto_key: Some(DEAD_LETTERS_KEY.to_owned()),
        opened_at: now,
    };

    laravel::db::transaction(async |_| {
        let id = ports.incidents().add(scope, &new).await?;
        written(
            ports,
            tenant,
            None,
            AuditAction::IncidentOpened,
            id,
            json!({
                "automatic": true,
                "kind": new.kind.as_str(),
                "severity": new.severity.as_str(),
            }),
        )
        .await?;

        Ok(Some(id))
    })
    .await
}

async fn ring_overrun(
    ports: &impl IncidentPorts,
    tenant: &Tenant,
    scope: TenantScope,
    now: Timestamp,
) -> laravel::Result<u32> {
    let mut overrun = 0;
    for incident in ports.incidents().unresolved(scope).await? {
        if incident.status == IncidentStatus::Resolved {
            continue;
        }
        let targets = ports.incidents().targets(scope, incident.severity).await?;
        let clock = clock(&incident, &targets, now);
        if clock.respond.is_some_and(|phase| phase.overrun()) {
            let title = format!(
                "Insiden {} belum ditanggapi sesuai target: {}",
                incident.severity.as_str(),
                incident.title
            );
            ports
                .bell()
                .tell_managers(tenant, &respond_key(incident.id), &title)
                .await?;
            overrun += 1;
        }
        if clock.restore.is_some_and(|phase| phase.overrun()) {
            let title = format!(
                "Insiden {} belum pulih sesuai target: {}",
                incident.severity.as_str(),
                incident.title
            );
            ports
                .bell()
                .tell_managers(tenant, &restore_key(incident.id), &title)
                .await?;
            overrun += 1;
        }
    }

    Ok(overrun)
}
