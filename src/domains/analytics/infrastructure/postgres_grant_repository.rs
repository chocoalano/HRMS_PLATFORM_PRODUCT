//! The grants of report exports in PostgreSQL: the rows of the requests for exports that say `report`.
//! Each statement names the tenant and the kind, so that neither another tenant's grant nor the file
//! of identity numbers is ever read or written here. A count is moved on only from the number that
//! was read, in the one statement that checks the rest, so that two at once are not both let through.

use std::collections::HashMap;

use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::{AnalyticsExportRequest as Row, AnalyticsReportRun as Run};
use crate::domains::analytics::domain::export::{ExportFormat, Grant, NewGrant, Verdict, class_name, class_parse};
use crate::domains::analytics::domain::fields::Classification;
use crate::domains::analytics::domain::repositories::GrantRepository;
use crate::shared::tenancy::TenantScope;

pub struct PostgresGrantRepository;

const REPORT: &str = "report";

fn count(number: i32) -> u32 {
    u32::try_from(number).unwrap_or_default()
}

fn entity(row: Row) -> Option<Grant> {
    Some(Grant {
        id: row.id,
        run_id: row.report_run_id?,
        requested_by_sub: row.requested_by_sub,
        purpose: row.purpose,
        format: ExportFormat::parse(&row.format)?,
        // A grant that does not say how sensitive it is is the most sensitive.
        class: row
            .classification
            .as_deref()
            .and_then(class_parse)
            .unwrap_or(Classification::Sensitive),
        verdict: Verdict::parse(&row.decision)?,
        decided_by_sub: row.decided_by_sub,
        expires_at: row.expires_at,
        watermark: row.watermark.unwrap_or_default(),
        max_downloads: count(row.max_downloads),
        download_count: count(row.download_count),
        revoked_at: row.revoked_at,
        alerted_at: row.alerted_at,
        created_at: row.created_at,
    })
}

async fn fetch(scope: TenantScope, id: u64) -> laravel::Result<Option<Row>> {
    Row::query()
        .filter(Row::tenant_id.eq(scope.id()) & Row::kind.eq(REPORT) & Row::id.eq(id))
        .first()
        .await
}

impl GrantRepository for PostgresGrantRepository {
    async fn add(&self, scope: TenantScope, new: NewGrant) -> laravel::Result<Grant> {
        let row = create!(Row {
            tenant_id: scope.id(),
            requested_by_sub: new.requested_by_sub.clone(),
            purpose: new.purpose.clone(),
            format: new.format.as_str().to_owned(),
            decision: new.verdict.as_str().to_owned(),
            decided_by_sub: new.decided_by_sub.clone(),
            expires_at: new.expires_at,
            kind: REPORT.to_owned(),
            report_run_id: Some(new.run_id),
            classification: Some(class_name(new.class).to_owned()),
            watermark: Some(new.watermark.clone()),
        })
        .await?;

        entity(row).ok_or_else(|| laravel::Error::msg("the grant that was just written is not readable"))
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Grant>> {
        Ok(fetch(scope, id).await?.and_then(entity))
    }

    async fn of_run(&self, scope: TenantScope, run_id: u64) -> laravel::Result<Vec<Grant>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::kind.eq(REPORT) & Row::report_run_id.eq(run_id))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(entity).collect())
    }

    async fn waiting(&self, scope: TenantScope) -> laravel::Result<Vec<(Grant, String)>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::kind.eq(REPORT) & Row::decision.eq(Verdict::Pending.as_str()))
            .order_by(Row::id.asc())
            .get()
            .await?;
        let wanted: Vec<u64> = rows.iter().filter_map(|row| row.report_run_id).collect();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let runs = Run::query()
            .filter(Run::tenant_id.eq(scope.id()) & Run::id.is_in(wanted))
            .get()
            .await?;
        let public: HashMap<u64, String> = runs.into_iter().map(|run| (run.id, run.public_id)).collect();

        Ok(rows
            .into_iter()
            .filter_map(entity)
            .filter_map(|grant| public.get(&grant.run_id).cloned().map(|id| (grant, id)))
            .collect())
    }

    async fn standing(&self, scope: TenantScope, now: Timestamp) -> laravel::Result<Vec<(Grant, String)>> {
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::kind.eq(REPORT)
                    & Row::decision.eq(Verdict::Approved.as_str())
                    & Row::revoked_at.is_null()
                    & Row::expires_at.ge(now),
            )
            .order_by(Row::id.asc())
            .get()
            .await?;
        let grants: Vec<Grant> = rows.into_iter().filter_map(entity).collect();
        let wanted: Vec<u64> = grants.iter().map(|grant| grant.run_id).collect();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let runs = Run::query()
            .filter(Run::tenant_id.eq(scope.id()) & Run::id.is_in(wanted))
            .get()
            .await?;
        let public: HashMap<u64, String> = runs.into_iter().map(|run| (run.id, run.public_id)).collect();

        Ok(grants
            .into_iter()
            .filter(|grant| grant.download_count < grant.max_downloads)
            .filter_map(|grant| public.get(&grant.run_id).cloned().map(|id| (grant, id)))
            .collect())
    }

    async fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        verdict: Verdict,
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<bool> {
        let waiting = Row::tenant_id.eq(scope.id())
            & Row::kind.eq(REPORT)
            & Row::id.eq(id)
            & Row::decision.eq(Verdict::Pending.as_str());
        let written = update!(Row::query().filter(waiting) {
            decision: verdict.as_str().to_owned(),
            decided_by_sub: Some(by_sub.to_owned()),
            expires_at: expires_at,
        })
        .await?;

        Ok(written > 0)
    }

    async fn revoke(&self, scope: TenantScope, id: u64, now: Timestamp) -> laravel::Result<bool> {
        let Some(row) = fetch(scope, id).await? else {
            return Ok(false);
        };
        if row.decision != Verdict::Approved.as_str() || row.download_count >= row.max_downloads {
            return Ok(false);
        }
        let standing = Row::tenant_id.eq(scope.id())
            & Row::kind.eq(REPORT)
            & Row::id.eq(id)
            & Row::decision.eq(Verdict::Approved.as_str())
            & Row::revoked_at.is_null()
            & Row::download_count.eq(row.download_count);
        let written = update!(Row::query().filter(standing) { revoked_at: Some(now) }).await?;

        Ok(written > 0)
    }

    async fn claim_download(&self, scope: TenantScope, id: u64, now: Timestamp) -> laravel::Result<bool> {
        let Some(row) = fetch(scope, id).await? else {
            return Ok(false);
        };
        if row.download_count >= row.max_downloads {
            return Ok(false);
        }
        // The count it was read at is part of the condition: of two that read the same, one writes.
        let open = Row::tenant_id.eq(scope.id())
            & Row::kind.eq(REPORT)
            & Row::id.eq(id)
            & Row::decision.eq(Verdict::Approved.as_str())
            & Row::revoked_at.is_null()
            & Row::expires_at.ge(now)
            & Row::download_count.eq(row.download_count);
        let written = update!(Row::query().filter(open) { download_count: row.download_count + 1 }).await?;

        Ok(written > 0)
    }

    async fn mark_alerted(&self, scope: TenantScope, id: u64, now: Timestamp) -> laravel::Result<()> {
        let waiting = Row::tenant_id.eq(scope.id()) & Row::kind.eq(REPORT) & Row::id.eq(id) & Row::alerted_at.is_null();
        update!(Row::query().filter(waiting) { alerted_at: Some(now) }).await?;

        Ok(())
    }
}
