//! The log of exports, for those who watch the trail: each request for a file of identity numbers or of
//! a report, and each file that was taken, in the gate or out of it, newest first. It only reads, and
//! shows who, when, what for, which run and how many rows; never what was in the file, and never the
//! filters it was made with.

use std::collections::HashMap;

use serde_json::Value;

use crate::domains::analytics::application::ports::{Holders, Ports};
use crate::domains::analytics::domain::export_log::{
    Entry, Kind, Log, LogRefusal, Query, RequestRow, Source, TrailRow,
};
use crate::domains::analytics::domain::repositories::AuditReader;
use crate::domains::analytics::domain::taxonomy::{self, Category};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};

fn of_request(row: RequestRow) -> Entry {
    let label = match row.kind {
        Kind::Identity => "Permintaan ekspor identitas karyawan",
        Kind::Report | Kind::Domain => "Permintaan ekspor laporan khusus",
    };

    Entry {
        at: row.created_at,
        source: Source::Request,
        kind: row.kind,
        label: label.to_owned(),
        action: None,
        by_sub: Some(row.requested_by_sub),
        purpose: filled(Some(row.purpose)),
        run_id: row.run_id,
        rows: None,
        decision: Some(row.decision),
        decided_by_sub: row.decided_by_sub,
        class: row.class,
        downloads: Some(row.downloads),
        revoked: row.revoked,
        subject: None,
        ungated: false,
    }
}

/// What a text says, if it says anything.
fn filled(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty())
}

fn word(meta: &Value, key: &str) -> Option<String> {
    filled(meta.get(key).and_then(Value::as_str).map(str::to_owned))
}

/// The first of these that is a whole number: domains say how many rows in their own word.
fn number(meta: &Value) -> Option<u64> {
    ["count", "rows", "row_count"]
        .into_iter()
        .find_map(|key| meta.get(key).and_then(Value::as_u64))
}

/// A trail row whose action the taxonomy does not know as an export is not a line of the log.
fn of_trail(row: TrailRow) -> Option<Entry> {
    let classified = taxonomy::classify(&row.action)?;
    if classified.category != Category::Export {
        return None;
    }
    let kind = match row.action.as_str() {
        "employee.identity_exported" => Kind::Identity,
        "analytics.report_export_downloaded" => Kind::Report,
        _ => Kind::Domain,
    };

    Some(Entry {
        at: row.created_at,
        source: Source::Trail,
        kind,
        label: classified.label.to_owned(),
        by_sub: row.actor_sub,
        // What the access says it was for, in its own column, wins over what a domain put in `meta`.
        purpose: filled(row.purpose).or_else(|| word(&row.meta, "purpose")),
        run_id: word(&row.meta, "run_id"),
        rows: number(&row.meta),
        decision: None,
        decided_by_sub: None,
        class: word(&row.meta, "class"),
        downloads: None,
        revoked: false,
        subject: row.subject,
        ungated: taxonomy::leaves_without_gate(&row.action),
        action: Some(row.action),
    })
}

/// The log, as far as `query` asks.
pub async fn read(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    query: Query,
) -> laravel::Result<Result<Log, LogRefusal>> {
    let watchers = ports.holders().holding(tenant, permission::AUDIT_VIEW).await?;
    if !watchers.contains(&actor.sub) {
        return Ok(Err(LogRefusal::NotAllowed));
    }

    let scope = TenantScope::of(tenant);
    let limit = query.bounded();
    let query = Query { limit, ..query };
    let taken = ports
        .trail()
        .taken(scope, &taxonomy::actions_of(Category::Export), &query)
        .await?;
    let requests = ports.trail().requests(scope, &query).await?;

    let mut entries: Vec<Entry> = taken
        .into_iter()
        .filter_map(of_trail)
        .chain(requests.into_iter().map(of_request))
        .collect();
    // Each source gave its newest `limit`, so the newest `limit` of both are among them.
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    entries.truncate(limit as usize);
    let ungated = entries.iter().filter(|entry| entry.ungated).count();

    Ok(Ok(Log { entries, ungated }))
}

/// The names on the accounts the log speaks of, by platform id; an account that is gone has none.
pub async fn names(ports: &impl Ports, tenant: &Tenant, log: &Log) -> laravel::Result<HashMap<String, String>> {
    let mut subs: Vec<String> = log
        .entries
        .iter()
        .flat_map(|entry| [entry.by_sub.clone(), entry.decided_by_sub.clone()])
        .flatten()
        .collect();
    subs.sort();
    subs.dedup();

    Ok(ports
        .trail()
        .directory(TenantScope::of(tenant), &subs, &[])
        .await?
        .accounts)
}
