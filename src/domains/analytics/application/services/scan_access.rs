//! Watching for unusual access: one scan of the trail for one tenant, the findings it leaves, and what
//! those who answer for the trail do with them. A scan only reads the trail; it writes the findings, and
//! tells those who watch, in one transaction, so that a finding nobody was told of is not kept.

use std::collections::{BTreeSet, HashMap};

use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use crate::domains::analytics::application::commands::DecideFinding;
use crate::domains::analytics::application::ports::{Accounts, Holders, Journal, Ports, Team};
use crate::domains::analytics::domain::anomaly::{
    self, AccessSample, AnomalyRefusal, Finding, Kind, LOOKBACK_HOURS, RECENT_MINUTES, RawSample, SAMPLE_LIMIT,
    Severity, Status, Watched,
};
use crate::domains::analytics::domain::events::{AuditAction, AuditEntry};
use crate::domains::analytics::domain::repositories::{AnomalyRepository, SettingsRepository};
use crate::domains::analytics::domain::settings::WorkingHours;
use crate::domains::analytics::domain::taxonomy::{self, Category};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::zone;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The permissions whose being given is watched: a file taken soon after one is given is a finding.
pub const WATCHED_GRANTS: [&str; 4] = [
    permission::AUDIT_VIEW,
    permission::AUDIT_MANAGE,
    permission::EMPLOYEES_SENSITIVE,
    permission::ANALYTICS_EXPORT,
];

/// What the rules are told to watch: the grants above, and what each role holds by the registry.
pub const WATCHED: Watched<'static> = Watched {
    permissions: &WATCHED_GRANTS,
    role_permissions: access::role_permissions,
};

type Done<T> = laravel::Result<Result<T, AnomalyRefusal>>;

/// What one scan did.
#[derive(Clone, Debug)]
pub struct Scanned {
    /// The rows of the trail the rules looked at.
    pub examined: usize,
    /// What the rules found, whether or not it was kept before.
    pub detected: usize,
    /// The findings kept for the first time.
    pub kept: Vec<Finding>,
}

async fn holds(ports: &impl Ports, tenant: &Tenant, actor: &User, wanted: &str) -> laravel::Result<bool> {
    Ok(ports.holders().holding(tenant, wanted).await?.contains(&actor.sub))
}

/// What the rules are given: the rows, with what they need that a row does not say of itself.
async fn samples_of(
    ports: &impl Ports,
    tenant: &Tenant,
    rows: &[RawSample],
    until: Timestamp,
    hours: &WorkingHours,
) -> laravel::Result<Vec<AccessSample>> {
    let scope = TenantScope::of(tenant);
    let people: BTreeSet<String> = rows.iter().filter_map(|row| row.actor_sub.clone()).collect();
    let exporters: Vec<String> = people.iter().cloned().collect();
    let firsts = ports
        .anomalies()
        .first_of(scope, &exporters, &taxonomy::actions_of(Category::Export))
        .await?;

    let recent = until - RECENT_MINUTES.minutes();
    let clocks = zone::zone();
    let mut stopped: HashMap<String, bool> = HashMap::new();
    let mut samples = Vec::new();
    for row in rows {
        let (Some(sub), Some(kind)) = (row.actor_sub.clone(), anomaly::kind_of(&row.action)) else {
            continue;
        };
        let grantee = if kind == Kind::Grant {
            let Some(account) = anomaly::grantee_of(row.subject.as_deref(), &row.meta, WATCHED) else {
                continue;
            };
            Some(account)
        } else {
            None
        };
        let employee = row
            .subject
            .as_deref()
            .and_then(taxonomy::object_of)
            .filter(|object| object.kind == "employee")
            .map(|object| object.id);
        let actor_shut_out = if matches!(kind, Kind::Read | Kind::Export) && row.at >= recent {
            match stopped.get(&sub) {
                Some(known) => *known,
                None => {
                    let now = ports.accounts().shut_out(tenant, &sub).await?;
                    stopped.insert(sub.clone(), now);
                    now
                }
            }
        } else {
            false
        };
        let day_start = clocks.instant(clocks.date_at(row.at).at(0, 0, 0, 0)).unwrap_or(row.at);
        samples.push(AccessSample {
            id: row.id,
            at: row.at,
            actor_user_id: row.actor_user_id,
            kind,
            employee,
            sensitive: kind == Kind::Export && anomaly::sensitive_export(&row.action, &row.meta),
            after_hours: hours.is_after(zone::local(row.at)),
            first_export: kind == Kind::Export && firsts.get(&sub) == Some(&row.id),
            actor_shut_out,
            day_start,
            grantee,
            actor_sub: sub,
        });
    }

    Ok(samples)
}

/// Tells those who hold audit.view, but the one it is about, that a finding was made. Once for each
/// finding: the key is the finding's.
async fn tell(ports: &impl Ports, tenant: &Tenant, finding: &Finding) -> laravel::Result<()> {
    if finding.severity != Severity::High {
        return Ok(());
    }
    let key = format!("anomaly:{}", finding.public_id);
    let name = ports
        .accounts()
        .user(&finding.actor_sub)
        .await?
        .map_or_else(|| finding.actor_sub.clone(), |person| person.name);
    let title = format!("Temuan akses tidak biasa: {} ({name}).", finding.rule.label());
    let watchers: Vec<String> = ports
        .holders()
        .holding(tenant, permission::AUDIT_VIEW)
        .await?
        .into_iter()
        .filter(|sub| *sub != finding.actor_sub)
        .collect();
    if watchers.is_empty() {
        return ports.team().stuck(tenant, &key, &title).await;
    }
    for sub in watchers {
        ports.team().notify(tenant, &sub, &key, &title, None).await?;
    }

    Ok(())
}

/// Looks at the window that ends at `until` and keeps what the rules find in it. Scanning the same
/// window again keeps nothing more.
pub async fn scan(ports: &impl Ports, tenant: &Tenant, until: Timestamp) -> laravel::Result<Scanned> {
    let scope = TenantScope::of(tenant);
    let watch = ports.settings().watch(scope).await?;
    let thresholds = watch.thresholds;
    let from = until - LOOKBACK_HOURS.hours();
    let rows = ports
        .anomalies()
        .samples(scope, &anomaly::scanned_actions(), from, until, SAMPLE_LIMIT)
        .await?;
    let samples = samples_of(ports, tenant, &rows, until, &watch.hours).await?;
    let hits = anomaly::detect(&samples, &thresholds);

    let kept = laravel::db::transaction(async |_| {
        let mut kept = Vec::new();
        for hit in &hits {
            if let Some(finding) = ports.anomalies().record(scope, hit).await? {
                tell(ports, tenant, &finding).await?;
                kept.push(finding);
            }
        }

        Ok(kept)
    })
    .await?;

    Ok(Scanned {
        examined: rows.len(),
        detected: hits.len(),
        kept,
    })
}

/// The findings, the newest first; those who watch the trail may read them.
pub async fn findings(ports: &impl Ports, tenant: &Tenant, actor: &User, status: Option<Status>) -> Done<Vec<Finding>> {
    if !holds(ports, tenant, actor, permission::AUDIT_VIEW).await? {
        return Ok(Err(AnomalyRefusal::NotAllowed));
    }

    Ok(Ok(ports.anomalies().list(TenantScope::of(tenant), status, 200).await?))
}

async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    command: DecideFinding,
    status: Status,
    action: AuditAction,
) -> Done<Finding> {
    if !holds(ports, tenant, actor, permission::AUDIT_MANAGE).await? {
        return Ok(Err(AnomalyRefusal::NotAllowed));
    }
    let note = match anomaly::note(&command.note) {
        Ok(note) => note,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let Some(found) = ports.anomalies().find(scope, &command.finding_id).await? else {
            return Ok(Err(AnomalyRefusal::NotFound));
        };
        if found.status != Status::Open {
            return Ok(Err(AnomalyRefusal::AlreadyDecided));
        }
        // Two at once: the one that finds the finding still open decides it, the other is told.
        let at = laravel::now().timestamp();
        if !ports
            .anomalies()
            .decide(scope, found.id, status, &actor.sub, &note, at)
            .await?
        {
            return Ok(Err(AnomalyRefusal::AlreadyDecided));
        }
        let entry = AuditEntry {
            action,
            subject: format!("anomaly:{}", found.public_id),
            meta: json!({ "finding": found.public_id, "rule": found.rule.as_str() }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        let decided = ports
            .anomalies()
            .find(scope, &found.public_id)
            .await?
            .ok_or_else(|| laravel::Error::msg("the finding that was just decided is not there"))?;

        Ok(Ok(decided))
    })
    .await
}

/// Says the finding was seen and is dealt with.
pub async fn acknowledge(ports: &impl Ports, tenant: &Tenant, actor: &User, command: DecideFinding) -> Done<Finding> {
    decide(
        ports,
        tenant,
        actor,
        command,
        Status::Acknowledged,
        AuditAction::AnomalyAcknowledged,
    )
    .await
}

/// Says the finding is nothing to worry about, and why.
pub async fn dismiss(ports: &impl Ports, tenant: &Tenant, actor: &User, command: DecideFinding) -> Done<Finding> {
    decide(
        ports,
        tenant,
        actor,
        command,
        Status::Dismissed,
        AuditAction::AnomalyDismissed,
    )
    .await
}
