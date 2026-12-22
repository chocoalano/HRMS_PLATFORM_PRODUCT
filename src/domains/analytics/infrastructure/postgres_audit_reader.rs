//! The requests for exports and the trail, read for the log of exports. Nothing here writes, and each
//! statement names the tenant: another tenant's requests, runs and trail share the tables and are
//! never read.

use std::collections::{HashMap, HashSet};

use super::records::{AnalyticsExportRequest as Request, AnalyticsReportRun as Run};
use crate::domains::analytics::domain::export_log::{Kind, Query, RequestRow, TrailRow};
use crate::domains::analytics::domain::repositories::AuditReader;
use crate::domains::analytics::domain::trail::{CHAIN_LIMIT, Directory, HopSource, Raw, RawHop, Staff, TrailFilter};
use crate::domains::integrations::ports as integrations_ports;
use crate::domains::integrations::share_figures;
use crate::domains::organization::{People as _, Ports as _, ports as organization};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::events;
use crate::shared::tenancy::TenantScope;

pub struct PostgresAuditReader;

fn count(number: i32) -> u32 {
    u32::try_from(number).unwrap_or_default()
}

/// The public ids of the runs the requests are about, by the tenant's own numbers.
async fn runs_of(scope: TenantScope, rows: &[Request]) -> laravel::Result<HashMap<u64, String>> {
    let wanted: Vec<u64> = rows.iter().filter_map(|row| row.report_run_id).collect();
    if wanted.is_empty() {
        return Ok(HashMap::new());
    }
    let found = Run::query()
        .filter(Run::tenant_id.eq(scope.id()) & Run::id.is_in(wanted))
        .get()
        .await?;

    Ok(found.into_iter().map(|run| (run.id, run.public_id.clone())).collect())
}

impl AuditReader for PostgresAuditReader {
    async fn requests(&self, scope: TenantScope, query: &Query) -> laravel::Result<Vec<RequestRow>> {
        let mut wanted = Request::tenant_id.eq(scope.id());
        if let Some(sub) = &query.by_sub {
            wanted &= Request::requested_by_sub.eq(sub.clone());
        }
        if let Some(from) = query.from {
            wanted &= Request::created_at.ge(from);
        }
        if let Some(until) = query.until {
            wanted &= Request::created_at.le(until);
        }
        let rows = Request::query()
            .filter(wanted)
            .order_by(Request::created_at.desc())
            .order_by(Request::id.desc())
            .limit(u64::from(query.bounded()))
            .get()
            .await?;
        let runs = runs_of(scope, &rows).await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let kind = match row.kind.as_str() {
                    "identity" => Kind::Identity,
                    "report" => Kind::Report,
                    _ => return None,
                };
                Some(RequestRow {
                    id: row.id,
                    kind,
                    requested_by_sub: row.requested_by_sub.clone(),
                    purpose: row.purpose.clone(),
                    format: row.format.clone(),
                    decision: row.decision.clone(),
                    decided_by_sub: row.decided_by_sub.clone(),
                    run_id: row.report_run_id.and_then(|id| runs.get(&id).cloned()),
                    class: row.classification.clone(),
                    downloads: count(row.download_count),
                    revoked: row.revoked_at.is_some(),
                    created_at: row.created_at,
                })
            })
            .collect())
    }

    async fn taken(&self, scope: TenantScope, actions: &[&str], query: &Query) -> laravel::Result<Vec<TrailRow>> {
        let names: Vec<String> = actions.iter().map(|action| (*action).to_owned()).collect();
        let mut wanted = AuditEvent::tenant_id.eq(scope.id()) & AuditEvent::action.is_in(names);
        if let Some(sub) = &query.by_sub {
            wanted &= AuditEvent::actor_sub.eq(sub.clone());
        }
        if let Some(from) = query.from {
            wanted &= AuditEvent::created_at.ge(from);
        }
        if let Some(until) = query.until {
            wanted &= AuditEvent::created_at.le(until);
        }
        let rows = AuditEvent::query()
            .filter(wanted)
            .order_by(AuditEvent::id.desc())
            .limit(u64::from(query.bounded()))
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| TrailRow {
                id: row.id,
                action: row.action.clone(),
                subject: row.subject.clone(),
                actor_sub: row.actor_sub.clone(),
                purpose: row.purpose.clone(),
                meta: row.meta.0.clone(),
                created_at: row.created_at,
            })
            .collect())
    }

    async fn search(&self, scope: TenantScope, filter: &TrailFilter) -> laravel::Result<Vec<Raw>> {
        let mut wanted = AuditEvent::tenant_id.eq(scope.id());
        if let Some(sub) = &filter.by_sub {
            wanted &= AuditEvent::actor_sub.eq(sub.clone());
        }
        if let Some(actions) = filter.actions() {
            if actions.is_empty() {
                return Ok(Vec::new());
            }
            wanted &= AuditEvent::action.is_in(actions);
        }
        if let Some(subject) = filter.subject() {
            wanted &= AuditEvent::subject.eq(subject);
        }
        if let Some(from) = filter.from {
            wanted &= AuditEvent::created_at.ge(from);
        }
        if let Some(until) = filter.until {
            wanted &= AuditEvent::created_at.le(until);
        }
        if let Some(correlation) = &filter.correlation_id {
            wanted &= AuditEvent::correlation_id.eq(correlation.clone());
        }
        if let Some(before) = filter.before {
            wanted &= AuditEvent::id.lt(before);
        }
        // One more than a page, so that the caller can tell whether there is another.
        let rows = AuditEvent::query()
            .filter(wanted)
            .order_by(AuditEvent::id.desc())
            .limit(u64::from(filter.bounded()) + 1)
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| Raw {
                id: row.id,
                action: row.action.clone(),
                subject: row.subject.clone(),
                actor_sub: row.actor_sub.clone(),
                correlation_id: row.correlation_id.clone(),
                purpose: row.purpose.clone(),
                meta: row.meta.0.clone(),
                before_hash: row.before_hash.clone(),
                after_hash: row.after_hash.clone(),
                created_at: row.created_at,
            })
            .collect())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Raw>> {
        let row = AuditEvent::query()
            .filter(AuditEvent::tenant_id.eq(scope.id()) & AuditEvent::id.eq(id))
            .first()
            .await?;

        Ok(row.map(|row| Raw {
            id: row.id,
            action: row.action.clone(),
            subject: row.subject.clone(),
            actor_sub: row.actor_sub.clone(),
            correlation_id: row.correlation_id.clone(),
            purpose: row.purpose.clone(),
            meta: row.meta.0.clone(),
            before_hash: row.before_hash.clone(),
            after_hash: row.after_hash.clone(),
            created_at: row.created_at,
        }))
    }

    async fn hops(&self, scope: TenantScope, correlation_id: &str) -> laravel::Result<Vec<RawHop>> {
        let limit = u64::from(CHAIN_LIMIT);
        let events = events::by_correlation(scope, correlation_id, limit).await?;
        let sent = share_figures::deliveries_of(&integrations_ports(), scope, correlation_id).await?;

        let mut hops: Vec<RawHop> = events
            .into_iter()
            .map(|event| RawHop {
                source: HopSource::Outbox,
                state: if event.failed_at.is_some() {
                    "failed"
                } else if event.published_at.is_some() {
                    "published"
                } else {
                    "pending"
                }
                .to_owned(),
                attempts: count(event.attempts),
                name: event.name,
                subject: event.subject,
                at: event.occurred_at,
            })
            .chain(sent.into_iter().map(|line| RawHop {
                source: HopSource::Delivery,
                name: line.event_name,
                subject: line.subject,
                at: line.created_at,
                state: line.status.to_owned(),
                attempts: line.attempts,
            }))
            .collect();
        // At the same moment an event comes before the delivery it caused.
        hops.sort_by_key(|hop| (hop.at, hop.source as u8));
        hops.truncate(CHAIN_LIMIT as usize);

        Ok(hops)
    }

    async fn directory(
        &self,
        scope: TenantScope,
        accounts: &[String],
        employees: &[u64],
    ) -> laravel::Result<Directory> {
        let mut directory = Directory::default();
        if !accounts.is_empty() {
            // The name on an account that is still there; a deleted one is shown by the platform's id.
            let found = User::query()
                .filter(User::sub.is_in(accounts.to_vec()) & User::deleted_at.is_null())
                .get()
                .await?;
            directory.accounts = found.into_iter().map(|user| (user.sub, user.name)).collect();
        }
        if !employees.is_empty() {
            let wanted: HashSet<u64> = employees.iter().copied().collect();
            directory.people = organization()
                .people()
                .all(scope)
                .await?
                .into_iter()
                .filter(|person| wanted.contains(&person.id))
                .map(|person| {
                    (
                        person.id,
                        Staff {
                            number: person.number,
                            name: person.name,
                        },
                    )
                })
                .collect();
        }

        Ok(directory)
    }
}
