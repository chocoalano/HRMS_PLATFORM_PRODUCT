//! Reading the trail: a page of it, and the chain of one correlation id. Whatever is read goes through
//! `mask` before it leaves, so that nobody is shown what the taxonomy does not let them see. Reading
//! writes nothing: the decision of K9 is that a page view does not add a row to the trail (the log of
//! exports and the detection of unusual access read the access that was written, not the reading).

use std::collections::{BTreeSet, HashMap};

use crate::domains::analytics::application::ports::{Holders, Ports, Viewers};
use crate::domains::analytics::domain::governance::Correction;
use crate::domains::analytics::domain::repositories::{AuditReader, GovernanceRepository};
use crate::domains::analytics::domain::taxonomy;
use crate::domains::analytics::domain::trail::{
    CHAIN_LIMIT, Chain, Entry, Page, Raw, RawHop, TrailFilter, TrailRefusal, mask, mask_hop,
};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};

async fn may_read(ports: &impl Ports, tenant: &Tenant, actor: &User) -> laravel::Result<bool> {
    let readers = ports.holders().holding(tenant, permission::AUDIT_VIEW).await?;

    Ok(readers.contains(&actor.sub))
}

/// Who and what the rows and hops name: the platform's ids of the actors, and the ids of employees.
fn names_in(rows: &[Raw], hops: &[RawHop]) -> (Vec<String>, Vec<u64>) {
    let mut accounts = BTreeSet::new();
    let mut employees = BTreeSet::new();
    let subjects = rows
        .iter()
        .filter_map(|row| row.subject.as_deref())
        .chain(hops.iter().map(|hop| hop.subject.as_str()));
    for subject in subjects {
        if let Some(object) = taxonomy::object_of(subject).filter(|object| object.kind == "employee") {
            employees.insert(object.id);
        }
    }
    accounts.extend(rows.iter().filter_map(|row| row.actor_sub.clone()));

    (accounts.into_iter().collect(), employees.into_iter().collect())
}

/// The rows as the reader may see them, with the notes the keepers wrote beside each.
async fn shown(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    rows: Vec<Raw>,
    hops: Vec<RawHop>,
) -> laravel::Result<(Vec<Entry>, Vec<crate::domains::analytics::domain::trail::Hop>)> {
    let scope = TenantScope::of(tenant);
    let (accounts, employees) = names_in(&rows, &hops);
    let directory = ports.trail().directory(scope, &accounts, &employees).await?;
    let viewer = ports.viewers().of(tenant, actor).await?;
    let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
    let mut notes: HashMap<u64, Vec<Correction>> = HashMap::new();
    for note in ports.governance().corrections_of(scope, &ids).await? {
        notes.entry(note.audit_event_id).or_default().push(note);
    }

    let entries = rows
        .into_iter()
        .map(|row| {
            let mut entry = mask(row, &viewer, &directory);
            entry.corrections = notes.remove(&entry.id).unwrap_or_default();
            entry
        })
        .collect();
    let hops = hops.into_iter().map(|hop| mask_hop(hop, &viewer, &directory)).collect();

    Ok((entries, hops))
}

/// The rows that fit the filter, the newest first, with the notes written beside them. The reader is
/// asked for one more row than a page holds, to know whether there is a next one.
pub async fn search(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    filter: TrailFilter,
) -> laravel::Result<Result<Page, TrailRefusal>> {
    if !may_read(ports, tenant, actor).await? {
        return Ok(Err(TrailRefusal::NotAllowed));
    }
    let limit = filter.bounded() as usize;
    let mut rows = ports.trail().search(TenantScope::of(tenant), &filter).await?;
    let next = if rows.len() > limit {
        rows.truncate(limit);
        rows.last().map(|row| row.id)
    } else {
        None
    };
    let (entries, _) = shown(ports, tenant, actor, rows, Vec::new()).await?;

    Ok(Ok(Page { entries, next }))
}

/// Everything one correlation id left: its rows of the trail (the oldest first, as many as the chain
/// holds), and the events and deliveries it caused.
pub async fn chain(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    correlation_id: &str,
) -> laravel::Result<Result<Chain, TrailRefusal>> {
    if !may_read(ports, tenant, actor).await? {
        return Ok(Err(TrailRefusal::NotAllowed));
    }
    let scope = TenantScope::of(tenant);
    let correlation_id = correlation_id.trim();
    if correlation_id.is_empty() {
        return Ok(Ok(Chain {
            correlation_id: String::new(),
            audit: Vec::new(),
            hops: Vec::new(),
        }));
    }

    let filter = TrailFilter {
        correlation_id: Some(correlation_id.to_owned()),
        limit: CHAIN_LIMIT,
        ..TrailFilter::default()
    };
    let mut rows = ports.trail().search(scope, &filter).await?;
    rows.truncate(CHAIN_LIMIT as usize);
    rows.reverse();
    let hops = ports.trail().hops(scope, correlation_id).await?;
    let (audit, hops) = shown(ports, tenant, actor, rows, hops).await?;

    Ok(Ok(Chain {
        correlation_id: correlation_id.to_owned(),
        audit,
        hops,
    }))
}

/// The names on these accounts, by platform id, for a page that shows who wrote or decided something. An
/// account that is gone has none.
pub async fn names(ports: &impl Ports, tenant: &Tenant, subs: &[String]) -> laravel::Result<HashMap<String, String>> {
    if subs.is_empty() {
        return Ok(HashMap::new());
    }

    Ok(ports
        .trail()
        .directory(TenantScope::of(tenant), subs, &[])
        .await?
        .accounts)
}
