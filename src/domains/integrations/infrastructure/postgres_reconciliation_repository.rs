//! The runs of the reconciliation in PostgreSQL.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::ReconciliationRunRow as Row;
use crate::domains::integrations::domain::repositories::ReconciliationRepository;
use crate::domains::integrations::domain::{NewRun, Run};
use crate::shared::tenancy::TenantScope;

pub struct PostgresReconciliationRepository;

fn mine(scope: TenantScope, id: u64) -> laravel::db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::id.eq(id)
}

fn stored(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

impl ReconciliationRepository for PostgresReconciliationRepository {
    async fn add(&self, scope: TenantScope, new: &NewRun) -> laravel::Result<u64> {
        let row = create!(Row {
            tenant_id: scope.id(),
            kind: new.kind.as_str().to_owned(),
            subscription_id: new.subscription_id.and_then(|id| i64::try_from(id).ok()),
            window_from: new.window.from,
            window_to: new.window.to,
            operator_sub: new.operator_sub.clone(),
            published: stored(new.published),
            received: new.received.map(stored),
            matched: stored(new.matched),
            missing: stored(new.missing),
            unknown: stored(new.unknown),
            duplicates: stored(new.duplicates),
            orphans: stored(new.orphans),
            recreated: stored(new.recreated),
            missing_ids: Json(new.missing_ids.clone()),
            unknown_ids: Json(new.unknown_ids.clone()),
            redelivered: 0,
        })
        .await?;

        Ok(row.id)
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Run>> {
        Ok(Row::query().filter(mine(scope, id)).first().await?.map(Run::from))
    }

    async fn recent(&self, scope: TenantScope, limit: u64) -> laravel::Result<Vec<Run>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(Run::from).collect())
    }

    async fn begin_redelivery(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        now: Timestamp,
    ) -> laravel::Result<bool> {
        let untaken = mine(scope, id) & Row::redelivered_at.is_null();
        let taken = update!(Row::query().filter(untaken) {
            redelivered_at: Some(now),
            redelivered_by: Some(by_sub.to_owned()),
        })
        .await?;

        Ok(taken > 0)
    }

    async fn finish_redelivery(&self, scope: TenantScope, id: u64, redelivered: u32) -> laravel::Result<()> {
        update!(Row::query().filter(mine(scope, id)) { redelivered: stored(redelivered) }).await?;

        Ok(())
    }
}
