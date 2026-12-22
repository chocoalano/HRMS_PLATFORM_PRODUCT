//! Requests for the identity file in PostgreSQL.

use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::ExportRequest as Row;
use crate::domains::employees::domain::repositories::ExportRequestRepository;
use crate::domains::employees::domain::{Decision, IdentityRequest, Wanted};
use crate::shared::tenancy::TenantScope;

pub struct PostgresExportRepository;

/// The rows of the identity file are the only ones this repository reads or writes: the table also
/// holds the grants of report exports.
const IDENTITY: &str = "identity";

impl ExportRequestRepository for PostgresExportRepository {
    async fn add(&self, scope: TenantScope, by_sub: &str, wanted: &Wanted) -> laravel::Result<IdentityRequest> {
        let row = create!(Row {
            tenant_id: scope.id(),
            requested_by_sub: by_sub,
            purpose: wanted.purpose.clone(),
            format: wanted.format.clone(),
            status_filter: wanted.status,
            decision: Decision::Pending,
        })
        .await?;

        Ok(entity(row))
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<IdentityRequest>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::kind.eq(IDENTITY) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(entity))
    }

    async fn recent(&self, scope: TenantScope, limit: u64) -> laravel::Result<Vec<IdentityRequest>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::kind.eq(IDENTITY))
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(entity).collect())
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<IdentityRequest>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::kind.eq(IDENTITY) & Row::decision.eq(Decision::Pending))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(entity).collect())
    }

    async fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        decision: Decision,
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<bool> {
        let pending = Row::tenant_id.eq(scope.id())
            & Row::kind.eq(IDENTITY)
            & Row::id.eq(id)
            & Row::decision.eq(Decision::Pending);
        let written = update!(Row::query().filter(pending) {
            decision: decision,
            decided_by_sub: Some(by_sub.to_owned()),
            expires_at: expires_at,
        })
        .await?;

        Ok(written > 0)
    }
}

fn entity(row: Row) -> IdentityRequest {
    IdentityRequest {
        id: row.id,
        requested_by_sub: row.requested_by_sub,
        wanted: Wanted {
            purpose: row.purpose,
            format: row.format,
            status: row.status_filter,
        },
        decision: row.decision,
        decided_by_sub: row.decided_by_sub,
        expires_at: row.expires_at,
        created_at: row.created_at,
    }
}
