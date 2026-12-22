//! The findings of the watch over access, in PostgreSQL, and the rows of the trail it reads. Nothing
//! here writes the trail, and every statement names the tenant.

use std::collections::HashMap;

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

use super::mappers;
use super::records::AnalyticsAnomalyFinding as Row;
use crate::domains::analytics::domain::anomaly::{Finding, Hit, RawGrant, RawSample, Status};
use crate::domains::analytics::domain::repositories::AnomalyRepository;
use crate::shared::audit::AuditEvent;
use crate::shared::tenancy::TenantScope;

pub struct PostgresAnomalyRepository;

/// How far an id may be out of step with its time, for the bound that keeps a scan off the old rows.
const SKEW_HOURS: i64 = 1;
const GRANT_ROWS: u64 = 2000;

fn names(meta: &Value, key: &str) -> Vec<String> {
    meta.get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

impl AnomalyRepository for PostgresAnomalyRepository {
    async fn samples(
        &self,
        scope: TenantScope,
        actions: &[&str],
        from: Timestamp,
        until: Timestamp,
        limit: u32,
    ) -> laravel::Result<Vec<RawSample>> {
        let wanted: Vec<String> = actions.iter().map(|action| (*action).to_owned()).collect();
        // Ids follow the clock, so the last row older than the window (and a margin) bounds the read from
        // below, found from the newest end of the table, and the index of actions does the rest.
        let floor = AuditEvent::query()
            .filter(AuditEvent::tenant_id.eq(scope.id()) & AuditEvent::created_at.lt(from - SKEW_HOURS.hours()))
            .order_by(AuditEvent::id.desc())
            .first()
            .await?
            .map_or(0, |row| row.id);
        let rows = AuditEvent::query()
            .filter(
                AuditEvent::tenant_id.eq(scope.id())
                    & AuditEvent::id.gt(floor)
                    & AuditEvent::action.is_in(wanted)
                    & AuditEvent::created_at.ge(from)
                    & AuditEvent::created_at.lt(until),
            )
            .order_by(AuditEvent::id.asc())
            .limit(u64::from(limit))
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| RawSample {
                id: row.id,
                at: row.created_at,
                actor_sub: row.actor_sub.clone(),
                actor_user_id: row.actor_user_id,
                action: row.action.clone(),
                subject: row.subject.clone(),
                meta: row.meta.0.clone(),
            })
            .collect())
    }

    async fn first_of(
        &self,
        scope: TenantScope,
        subs: &[String],
        actions: &[&str],
    ) -> laravel::Result<HashMap<String, u64>> {
        let wanted: Vec<String> = actions.iter().map(|action| (*action).to_owned()).collect();
        let mut firsts = HashMap::new();
        for sub in subs {
            let first = AuditEvent::query()
                .filter(
                    AuditEvent::tenant_id.eq(scope.id())
                        & AuditEvent::actor_sub.eq(sub.clone())
                        & AuditEvent::action.is_in(wanted.clone()),
                )
                .order_by(AuditEvent::id.asc())
                .first()
                .await?;
            if let Some(row) = first {
                firsts.insert(sub.clone(), row.id);
            }
        }

        Ok(firsts)
    }

    async fn grants_of(&self, scope: TenantScope, user_ids: &[u64]) -> laravel::Result<Vec<RawGrant>> {
        if user_ids.is_empty() {
            return Ok(Vec::new());
        }
        let subjects: Vec<String> = user_ids.iter().map(u64::to_string).collect();
        let rows = AuditEvent::query()
            .filter(
                AuditEvent::tenant_id.eq(scope.id())
                    & AuditEvent::action.eq("access.updated")
                    & AuditEvent::subject.is_in(subjects),
            )
            .order_by(AuditEvent::id.desc())
            .limit(GRANT_ROWS)
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                Some(RawGrant {
                    user_id: row.subject.as_deref()?.parse().ok()?,
                    at: row.created_at,
                    roles_before: names(&row.meta.0, "roles_before"),
                    roles_after: names(&row.meta.0, "roles_after"),
                    permissions_before: names(&row.meta.0, "permissions_before"),
                    permissions_after: names(&row.meta.0, "permissions_after"),
                })
            })
            .collect())
    }

    async fn record(&self, scope: TenantScope, hit: &Hit) -> laravel::Result<Option<Finding>> {
        // Two scans at once would both find nothing; the second waits, and finds what the first kept.
        let key = format!("analytics_anomaly:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;
        let kept = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::rule.eq(hit.rule.as_str())
                    & Row::actor_sub.eq(hit.actor_sub.clone())
                    & Row::window_start.eq(hit.window_start),
            )
            .exists()
            .await?;
        if kept {
            return Ok(None);
        }
        let row = create!(Row {
            tenant_id: scope.id(),
            public_id: laravel::str::uuid().to_string(),
            rule: hit.rule.as_str().to_owned(),
            actor_sub: hit.actor_sub.clone(),
            window_start: hit.window_start,
            window_end: hit.window_end,
            count: i32::try_from(hit.count).unwrap_or(i32::MAX),
            severity: hit.severity.as_str().to_owned(),
            evidence: Json(hit.evidence.clone()),
            status: Status::Open.as_str().to_owned(),
        })
        .await?;

        Ok(mappers::finding(row))
    }

    async fn find(&self, scope: TenantScope, public_id: &str) -> laravel::Result<Option<Finding>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::public_id.eq(public_id.to_owned()))
            .first()
            .await?;

        Ok(row.and_then(mappers::finding))
    }

    async fn list(&self, scope: TenantScope, status: Option<Status>, limit: u32) -> laravel::Result<Vec<Finding>> {
        let mut wanted = Row::tenant_id.eq(scope.id());
        if let Some(status) = status {
            wanted &= Row::status.eq(status.as_str());
        }
        let rows = Row::query()
            .filter(wanted)
            .order_by(Row::window_start.desc())
            .order_by(Row::id.desc())
            .limit(u64::from(limit))
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(mappers::finding).collect())
    }

    async fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        status: Status,
        by_sub: &str,
        note: &str,
        at: Timestamp,
    ) -> laravel::Result<bool> {
        let written = update!(Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::status.eq(Status::Open.as_str())) {
            status: status.as_str().to_owned(),
            handled_by_sub: Some(by_sub.to_owned()),
            handled_at: Some(at),
            note: Some(note.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }
}
