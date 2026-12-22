//! The rules of retention, the legal holds and the notes beside rows of the trail, in PostgreSQL. Each
//! statement names the tenant. Nothing here deletes: the tables refuse it, and the report of what could
//! be disposed of is one `SELECT` that counts.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde::Deserialize;

use super::records::{AuditCorrection as CorrectionRow, AuditLegalHold as HoldRow, AuditRetentionRule as RuleRow};
use crate::domains::analytics::domain::governance::{
    Correction, CorrectionKind, Hold, HoldScope, NewCorrection, NewHold, Release, Retention,
};
use crate::domains::analytics::domain::repositories::GovernanceRepository;
use crate::domains::analytics::domain::taxonomy::{Category, Object};
use crate::shared::tenancy::TenantScope;

pub struct PostgresGovernanceRepository;

fn years_of(number: i32) -> u32 {
    u32::try_from(number).unwrap_or_default()
}

/// `None` for the row of a kind the taxonomy no longer has.
fn rule(row: RuleRow) -> Option<Retention> {
    Some(Retention {
        category: Category::parse(&row.category)?,
        years: years_of(row.years),
        set_by_sub: row.set_by_sub,
        updated_at: row.updated_at,
    })
}

/// `None` for a row whose scope does not say what it holds.
fn hold(row: HoldRow) -> Option<Hold> {
    let scope = match row.scope_kind.as_str() {
        "object" => HoldScope::Object(Object {
            kind: row.object_kind?,
            id: u64::try_from(row.object_id?).ok()?,
        }),
        "actor" => HoldScope::Actor(row.actor_sub?),
        "period" => HoldScope::Period {
            from: row.period_from?,
            until: row.period_until?,
        },
        _ => return None,
    };

    Some(Hold {
        id: row.id,
        scope,
        reason: row.reason,
        placed_by_sub: row.placed_by_sub,
        placed_at: row.created_at,
        released: match (row.released_by_sub, row.released_at) {
            (Some(by_sub), Some(at)) => Some(Release {
                by_sub,
                at,
                reason: row.release_reason.unwrap_or_default(),
            }),
            _ => None,
        },
    })
}

fn correction(row: CorrectionRow) -> Option<Correction> {
    Some(Correction {
        id: row.id,
        audit_event_id: row.audit_event_id,
        kind: CorrectionKind::parse(&row.kind)?,
        reason: row.reason,
        by_sub: row.created_by_sub,
        at: row.created_at,
    })
}

#[derive(Deserialize)]
struct Month {
    month: String,
    count: u64,
}

impl GovernanceRepository for PostgresGovernanceRepository {
    async fn lock(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = format!("audit_governance:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn rules(&self, scope: TenantScope) -> laravel::Result<Vec<Retention>> {
        let rows = RuleRow::query()
            .filter(RuleRow::tenant_id.eq(scope.id()))
            .order_by(RuleRow::category.asc())
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(rule).collect())
    }

    async fn save_rule(&self, scope: TenantScope, category: Category, years: u32, by_sub: &str) -> laravel::Result<()> {
        let years = i32::try_from(years).unwrap_or(i32::MAX);
        let written = update!(RuleRow::query().filter(
            RuleRow::tenant_id.eq(scope.id()) & RuleRow::category.eq(category.as_str().to_owned())
        ) {
            years: years,
            set_by_sub: by_sub.to_owned(),
        })
        .await?;
        if written == 0 {
            create!(RuleRow {
                tenant_id: scope.id(),
                category: category.as_str().to_owned(),
                years: years,
                set_by_sub: by_sub.to_owned(),
            })
            .await?;
        }

        Ok(())
    }

    async fn holds(&self, scope: TenantScope, released: bool) -> laravel::Result<Vec<Hold>> {
        let mut wanted = HoldRow::tenant_id.eq(scope.id());
        if !released {
            wanted &= HoldRow::released_at.is_null();
        }
        let rows = HoldRow::query()
            .filter(wanted)
            .order_by(HoldRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(hold).collect())
    }

    async fn find_hold(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Hold>> {
        let row = HoldRow::query()
            .filter(HoldRow::tenant_id.eq(scope.id()) & HoldRow::id.eq(id))
            .first()
            .await?;

        Ok(row.and_then(hold))
    }

    async fn add_hold(&self, scope: TenantScope, new: NewHold) -> laravel::Result<Hold> {
        let (kind, object_kind, object_id, actor_sub, from, until) = match &new.scope {
            HoldScope::Object(object) => (
                "object",
                Some(object.kind.clone()),
                Some(i64::try_from(object.id).unwrap_or(i64::MAX)),
                None,
                None,
                None,
            ),
            HoldScope::Actor(sub) => ("actor", None, None, Some(sub.clone()), None, None),
            HoldScope::Period { from, until } => ("period", None, None, None, Some(*from), Some(*until)),
        };
        let row = create!(HoldRow {
            tenant_id: scope.id(),
            scope_kind: kind.to_owned(),
            object_kind: object_kind,
            object_id: object_id,
            actor_sub: actor_sub,
            period_from: from,
            period_until: until,
            reason: new.reason,
            placed_by_sub: new.placed_by_sub,
        })
        .await?;

        hold(row).ok_or_else(|| laravel::Error::msg("the hold that was just placed does not read back"))
    }

    async fn release_hold(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        reason: &str,
        at: Timestamp,
    ) -> laravel::Result<bool> {
        // Only a hold in force is released; the row of one that was is never written again.
        let written = update!(HoldRow::query().filter(
            HoldRow::tenant_id.eq(scope.id()) & HoldRow::id.eq(id) & HoldRow::released_at.is_null()
        ) {
            released_by_sub: Some(by_sub.to_owned()),
            released_at: Some(at),
            release_reason: Some(reason.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn corrections_of(&self, scope: TenantScope, event_ids: &[u64]) -> laravel::Result<Vec<Correction>> {
        if event_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = CorrectionRow::query()
            .filter(CorrectionRow::tenant_id.eq(scope.id()) & CorrectionRow::audit_event_id.is_in(event_ids.to_vec()))
            .order_by(CorrectionRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(correction).collect())
    }

    async fn add_correction(&self, scope: TenantScope, new: NewCorrection) -> laravel::Result<Correction> {
        let row = create!(CorrectionRow {
            tenant_id: scope.id(),
            audit_event_id: new.audit_event_id,
            kind: new.kind.as_str().to_owned(),
            reason: new.reason,
            created_by_sub: new.by_sub,
        })
        .await?;

        correction(row).ok_or_else(|| laravel::Error::msg("the note that was just written does not read back"))
    }

    async fn disposable(
        &self,
        scope: TenantScope,
        actions: &[&str],
        years: u32,
        as_of: Timestamp,
    ) -> laravel::Result<Vec<(String, u64)>> {
        if actions.is_empty() {
            return Ok(Vec::new());
        }
        let tenant = scope.id();
        let names = actions.join(",");
        let now = as_of.to_string();
        let years = i32::try_from(years).unwrap_or(i32::MAX);
        // Counts the rows of the kind, older than its years, that no hold in force keeps: a hold on
        // the object (the subject is `kind:id`), on the person, or on the period, both ends included.
        let found: Option<String> = db::query!(
            "SELECT coalesce(json_agg(json_build_object('month', t.month, 'count', t.total) ORDER BY t.month), '[]')::text
             FROM (
                 SELECT to_char(date_trunc('month', a.created_at), 'YYYY-MM') AS month, count(*) AS total
                 FROM audit_events AS a
                 WHERE a.tenant_id = {tenant}
                   AND a.action = ANY(string_to_array({names}::text, ','))
                   AND a.created_at < ((({now}::text)::timestamptz AT TIME ZONE 'UTC') - make_interval(years => {years}::int))
                   AND NOT EXISTS (
                       SELECT 1 FROM audit_legal_holds AS h
                       WHERE h.tenant_id = a.tenant_id AND h.released_at IS NULL AND (
                           (h.scope_kind = 'object' AND a.subject = h.object_kind || ':' || h.object_id::text)
                           OR (h.scope_kind = 'actor' AND a.actor_sub = h.actor_sub)
                           OR (h.scope_kind = 'period' AND a.created_at >= h.period_from AND a.created_at <= h.period_until)
                       )
                   )
                 GROUP BY 1
             ) AS t"
        )
        .scalar()
        .await?;
        let months: Vec<Month> = serde_json::from_str(found.as_deref().unwrap_or("[]"))?;

        Ok(months.into_iter().map(|line| (line.month, line.count)).collect())
    }
}
