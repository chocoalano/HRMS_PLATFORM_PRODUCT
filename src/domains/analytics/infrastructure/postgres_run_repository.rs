//! The runs of reports, in PostgreSQL. A row is written when the run is asked for and finished once;
//! nothing deletes it.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::mappers;
use super::records::AnalyticsReportRun as Row;
use crate::domains::analytics::domain::repositories::RunRepository;
use crate::domains::analytics::domain::run::{NewRun, Outcome, Run, RunKind, RunStatus};
use crate::shared::tenancy::TenantScope;

pub struct PostgresRunRepository;

async fn fetch(scope: TenantScope, id: u64) -> laravel::Result<Run> {
    Row::query()
        .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
        .first()
        .await?
        .and_then(mappers::run)
        .ok_or_else(|| laravel::Error::msg("the run that was just written is not there"))
}

/// The states of a run that has not ended.
fn waiting() -> Vec<String> {
    vec![
        RunStatus::Queued.as_str().to_owned(),
        RunStatus::Running.as_str().to_owned(),
    ]
}

impl RunRepository for PostgresRunRepository {
    async fn create(&self, scope: TenantScope, new: NewRun) -> laravel::Result<Run> {
        let row = create!(Row {
            tenant_id: scope.id(),
            public_id: laravel::str::uuid().to_string(),
            definition_id: new.definition_id,
            report_version: i32::try_from(new.report_version).unwrap_or(i32::MAX),
            dataset: new.dataset.clone(),
            kind: new.kind.as_str().to_owned(),
            status: RunStatus::Queued.as_str().to_owned(),
            requested_by_sub: new.requested_by_sub.clone(),
            params: Json(new.params.clone()),
            purpose: new.purpose.clone(),
            correlation_id: Some(new.correlation_id.clone()),
        })
        .await?;
        if let Some(outcome) = &new.outcome {
            self.finish(scope, row.id, outcome).await?;
        }

        fetch(scope, row.id).await
    }

    async fn find(&self, scope: TenantScope, definition_id: u64, public_id: &str) -> laravel::Result<Option<Run>> {
        let row = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::definition_id.eq(definition_id)
                    & Row::public_id.eq(public_id.to_owned()),
            )
            .first()
            .await?;

        Ok(row.and_then(mappers::run))
    }

    async fn by_public_id(&self, scope: TenantScope, public_id: &str) -> laravel::Result<Option<Run>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::public_id.eq(public_id.to_owned()))
            .first()
            .await?;

        Ok(row.and_then(mappers::run))
    }

    async fn of_asker(
        &self,
        scope: TenantScope,
        definition_id: u64,
        sub: &str,
        limit: u32,
    ) -> laravel::Result<Vec<Run>> {
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::definition_id.eq(definition_id)
                    & Row::requested_by_sub.eq(sub.to_owned())
                    & Row::kind.eq(RunKind::Run.as_str().to_owned()),
            )
            .order_by(Row::id.desc())
            .limit(u64::from(limit))
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(mappers::run).collect())
    }

    async fn claim(&self, scope: TenantScope, public_id: &str) -> laravel::Result<Option<Run>> {
        let held = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::public_id.eq(public_id.to_owned()))
            .lock_for_update()
            .first()
            .await?;
        let Some(row) = held.filter(|row| row.status == RunStatus::Queued.as_str()) else {
            return Ok(None);
        };
        update!(Row::query().filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(row.id)) {
            status: RunStatus::Running.as_str().to_owned(),
        })
        .await?;

        Ok(Some(fetch(scope, row.id).await?))
    }

    async fn finish(&self, scope: TenantScope, run_id: u64, outcome: &Outcome) -> laravel::Result<()> {
        let now: Timestamp = laravel::now().into();
        update!(Row::query().filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(run_id)) {
            status: outcome.status.as_str().to_owned(),
            effective_scope: outcome.effective_scope.clone().map(Json),
            row_count: outcome.row_count.map(|count| i32::try_from(count).unwrap_or(i32::MAX)),
            as_of: outcome.as_of,
            lineage: outcome.lineage.clone().map(Json),
            certification: outcome.certification.clone(),
            output_file: outcome.output_file.clone(),
            output_expires_at: outcome.output_expires_at,
            error: outcome.error.clone(),
            finished_at: Some(now),
        })
        .await?;

        Ok(())
    }

    async fn due_for_purge(&self, scope: TenantScope, now: Timestamp) -> laravel::Result<Vec<Run>> {
        let rows = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::status.eq(RunStatus::Succeeded.as_str().to_owned())
                    & Row::output_file.is_not_null()
                    & Row::output_expires_at.le(now),
            )
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(mappers::run).collect())
    }

    async fn stale(&self, scope: TenantScope, before: Timestamp) -> laravel::Result<Vec<Run>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::status.is_in(waiting()) & Row::updated_at.le(before))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(mappers::run).collect())
    }

    async fn hold_stale(&self, scope: TenantScope, run_id: u64, before: Timestamp) -> laravel::Result<Option<Run>> {
        let held = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(run_id))
            .lock_for_update()
            .first()
            .await?;

        Ok(held
            .filter(|row| waiting().contains(&row.status) && row.updated_at <= before)
            .and_then(mappers::run))
    }

    async fn expire(&self, scope: TenantScope, run_id: u64) -> laravel::Result<()> {
        update!(Row::query().filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(run_id)) {
            status: RunStatus::Expired.as_str().to_owned(),
            output_file: None::<String>,
        })
        .await?;

        Ok(())
    }
}
