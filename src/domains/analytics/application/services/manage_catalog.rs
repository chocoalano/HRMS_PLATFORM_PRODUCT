//! The catalog of metrics as a tenant has it: who answers for each, which are certified, which were
//! put away.

use std::collections::{BTreeMap, HashMap};

use serde_json::json;

use crate::domains::analytics::application::commands::{AssignOwner, Certify};
use crate::domains::analytics::application::ports::{Accounts, Holders, Journal, Ports};
use crate::domains::analytics::domain::certification::{
    CertState, Certification, NOTE_LENGTH, Standing, effective_state, is_official, may_certify, standing,
};
use crate::domains::analytics::domain::events::METRIC_CERTIFIED;
use crate::domains::analytics::domain::metrics::{MetricDefinition, MetricKey, catalog as definitions, definition};
use crate::domains::analytics::domain::repositories::CertificationRepository;
use crate::domains::analytics::domain::{AnalyticsRefusal, AuditAction, AuditEntry};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};

/// A metric of the code and what this tenant decided about it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub definition: &'static MetricDefinition,
    pub certification: Option<Certification>,
    pub state: CertState,
    pub standing: Standing,
}

type Outcome = laravel::Result<Result<Certification, AnalyticsRefusal>>;

fn subject(key: MetricKey) -> String {
    format!("analytics_metric:{}", key.as_str())
}

/// Every metric of the code, in the order of the catalog.
pub async fn catalog(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Entry>> {
    let kept = ports.certifications().all(scope).await?;

    Ok(definitions()
        .iter()
        .map(|one| {
            let certification = kept.iter().find(|row| row.key == one.key).cloned();
            Entry {
                definition: one,
                state: effective_state(one, certification.as_ref()),
                standing: standing(one, certification.as_ref()),
                certification,
            }
        })
        .collect())
}

/// The names of the accounts a page of the catalog speaks of, by platform id; an account that is gone
/// has none.
pub async fn names(ports: &impl Ports, subs: &[String]) -> laravel::Result<HashMap<String, String>> {
    let mut found = HashMap::new();
    for sub in subs {
        if found.contains_key(sub) {
            continue;
        }
        if let Some(user) = ports.accounts().user(sub).await? {
            found.insert(sub.clone(), user.name);
        }
    }

    Ok(found)
}

/// Who may be named the owner of a metric: those who hold an analytics permission here, by name.
pub async fn candidates(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Vec<(String, String)>> {
    let mut subs = ports.holders().holding(tenant, permission::ANALYTICS_VIEW).await?;
    subs.extend(ports.holders().holding(tenant, permission::ANALYTICS_MANAGE).await?);
    subs.sort();
    subs.dedup();
    let named = names(ports, &subs).await?;
    let by_name: BTreeMap<(String, String), ()> = subs
        .into_iter()
        .filter_map(|sub| named.get(&sub).map(|name| ((name.clone(), sub), ())))
        .collect();

    Ok(by_name.into_keys().map(|(name, sub)| (sub, name)).collect())
}

/// Certifies the metric at the version the code has. Certifying what is certified at that version
/// already writes nothing.
pub async fn certify(ports: &impl Ports, tenant: &Tenant, actor: &User, command: Certify) -> Outcome {
    let scope = TenantScope::of(tenant);
    let Some(key) = MetricKey::parse(&command.metric) else {
        return Ok(Err(AnalyticsRefusal::UnknownMetric));
    };
    let one = definition(key);
    let note = command.validation_note.trim();
    if note.chars().count() > NOTE_LENGTH {
        return Ok(Err(AnalyticsRefusal::NoteTooLong));
    }
    if one.class.needs_validation_note() && note.is_empty() {
        return Ok(Err(AnalyticsRefusal::NeedsValidationNote));
    }

    laravel::db::transaction(async |_| {
        ports.certifications().lock(scope).await?;
        let held = ports.certifications().find(scope, key).await?;
        if let Some(row) = held.as_ref().filter(|row| is_official(one, Some(row))) {
            return Ok(Ok(row.clone()));
        }
        let managers = ports.holders().holding(tenant, permission::ANALYTICS_MANAGE).await?;
        let owner = held.as_ref().and_then(|row| row.owner_sub.as_deref());
        if let Err(refusal) = may_certify(owner, &actor.sub, note, &managers) {
            return Ok(Err(refusal));
        }

        let row = Certification {
            key,
            version: one.version,
            state: CertState::Certified,
            owner_sub: held.and_then(|row| row.owner_sub),
            certified_by_sub: Some(actor.sub.clone()),
            certified_at: Some(laravel::now().into()),
            validation_note: note.to_owned(),
        };
        ports.certifications().save(scope, &row).await?;
        let entry = AuditEntry {
            action: AuditAction::MetricCertified,
            subject: subject(key),
            meta: json!({ "metric": key.as_str(), "version": one.version }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        ports
            .journal()
            .publish(
                tenant,
                actor,
                METRIC_CERTIFIED,
                &subject(key),
                json!({ "metric_key": key.as_str(), "version": one.version, "class": one.class.as_str() }),
            )
            .await?;

        Ok(Ok(row))
    })
    .await
}

/// Names who answers for a metric. It must be someone who holds an analytics permission here.
pub async fn assign_owner(ports: &impl Ports, tenant: &Tenant, actor: &User, command: AssignOwner) -> Outcome {
    let scope = TenantScope::of(tenant);
    let Some(key) = MetricKey::parse(&command.metric) else {
        return Ok(Err(AnalyticsRefusal::UnknownMetric));
    };
    let one = definition(key);

    laravel::db::transaction(async |_| {
        ports.certifications().lock(scope).await?;
        let mut people = ports.holders().holding(tenant, permission::ANALYTICS_VIEW).await?;
        people.extend(ports.holders().holding(tenant, permission::ANALYTICS_MANAGE).await?);
        if !people.contains(&command.owner_sub) {
            return Ok(Err(AnalyticsRefusal::UnknownOwner));
        }
        let held = ports.certifications().find(scope, key).await?;
        let before = held.as_ref().and_then(|row| row.owner_sub.clone());
        if before.as_deref() == Some(command.owner_sub.as_str())
            && let Some(row) = held
        {
            return Ok(Ok(row));
        }

        let row = Certification {
            owner_sub: Some(command.owner_sub.clone()),
            ..held.unwrap_or_else(|| untouched(key, one.version))
        };
        ports.certifications().save(scope, &row).await?;
        let entry = AuditEntry {
            action: AuditAction::MetricOwnerAssigned,
            subject: subject(key),
            meta: json!({ "metric": key.as_str(), "from": before, "to": command.owner_sub }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(row))
    })
    .await
}

/// Puts a metric away. It is certified again to be used again.
pub async fn retire(ports: &impl Ports, tenant: &Tenant, actor: &User, metric: &str) -> Outcome {
    let scope = TenantScope::of(tenant);
    let Some(key) = MetricKey::parse(metric) else {
        return Ok(Err(AnalyticsRefusal::UnknownMetric));
    };

    laravel::db::transaction(async |_| {
        ports.certifications().lock(scope).await?;
        let held = ports.certifications().find(scope, key).await?;
        if let Some(row) = held.as_ref().filter(|row| row.state == CertState::Retired) {
            return Ok(Ok(row.clone()));
        }

        let row = Certification {
            state: CertState::Retired,
            ..held.unwrap_or_else(|| untouched(key, definition(key).version))
        };
        ports.certifications().save(scope, &row).await?;
        let entry = AuditEntry {
            action: AuditAction::MetricRetired,
            subject: subject(key),
            meta: json!({ "metric": key.as_str(), "version": row.version }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(row))
    })
    .await
}

/// What a metric nobody decided about is, before the first decision is written.
fn untouched(key: MetricKey, version: u32) -> Certification {
    Certification {
        key,
        version,
        state: CertState::Draft,
        owner_sub: None,
        certified_by_sub: None,
        certified_at: None,
        validation_note: String::new(),
    }
}
