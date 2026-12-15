//! The access log, import runs and reconciliation items in PostgreSQL.

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::time::civil::Date;

use super::records::{ImportRun as Run, ReconciliationIssue as Row};
use crate::domains::employees::domain::repositories::OversightRepository;
use crate::domains::employees::domain::{AccessRecord, Difference, ImportRun, Issue, RowError, Source};
use crate::shared::audit::AuditEvent;
use crate::shared::tenancy::TenantScope;

/// How many of a refused file's problems are kept; the rest are only counted.
const KEPT_ERRORS: usize = 500;

pub struct PostgresOversightRepository;

impl OversightRepository for PostgresOversightRepository {
    async fn access_log(
        &self,
        scope: TenantScope,
        actions: Vec<String>,
        per_page: u64,
        page: Option<u64>,
    ) -> laravel::Result<Paginator<AccessRecord>> {
        let listed = AuditEvent::tenant_id.eq(scope.id()) & AuditEvent::action.is_in(actions);
        let found = AuditEvent::query()
            .filter(listed)
            .order_by(AuditEvent::id.desc())
            .paginate(per_page)
            .page(page)
            .await?;

        Ok(found.map(|event| AccessRecord {
            id: event.id,
            action: event.action.clone(),
            subject: event.subject.clone(),
            actor_sub: event.actor_sub.clone(),
            meta: event.meta.0.clone(),
            created_at: event.created_at,
        }))
    }

    async fn add_import_run(
        &self,
        scope: TenantScope,
        file_name: &str,
        actor_sub: &str,
        (created, updated): (u64, u64),
        errors: &[RowError],
    ) -> laravel::Result<()> {
        let outcome = if errors.is_empty() { "imported" } else { "rejected" };
        let kept: Vec<RowError> = errors.iter().take(KEPT_ERRORS).cloned().collect();
        create!(Run {
            tenant_id: scope.id(),
            file_name: file_name.chars().take(200).collect::<String>(),
            actor_sub: actor_sub,
            outcome: outcome,
            created: created,
            updated: updated,
            errors: Json(kept),
            error_count: errors.len() as u64,
        })
        .await?;

        Ok(())
    }

    async fn import_runs(&self, scope: TenantScope, limit: u64) -> laravel::Result<Vec<ImportRun>> {
        let rows = Run::query()
            .filter(Run::tenant_id.eq(scope.id()))
            .order_by(Run::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| ImportRun {
                id: row.id,
                file_name: row.file_name,
                actor_sub: row.actor_sub,
                created: row.created,
                updated: row.updated,
                errors: row.errors.0,
                error_count: row.error_count,
                created_at: row.created_at,
            })
            .collect())
    }

    async fn take_source(&self, scope: TenantScope, source: Source) -> laravel::Result<()> {
        let key = format!("reconciliation:{}:{source:?}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn open_issues(&self, scope: TenantScope) -> laravel::Result<Vec<Issue>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::resolved_at.is_null())
            .order_by(Row::due_on.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| Issue {
                id: row.id,
                source: row.source,
                employee_number: row.employee_number,
                field: row.field,
                hrms_value: row.hrms_value,
                source_value: row.source_value,
                owner_sub: row.owner_sub,
                due_on: row.due_on,
                resolution: row.resolution,
                resolved_at: row.resolved_at,
            })
            .collect())
    }

    async fn open_issue(
        &self,
        scope: TenantScope,
        source: Source,
        difference: &Difference,
        due_on: Date,
    ) -> laravel::Result<()> {
        let difference = difference.clone();
        create!(Row {
            tenant_id: scope.id(),
            source: source,
            employee_number: difference.employee_number,
            field: difference.field,
            hrms_value: difference.hrms_value,
            source_value: difference.source_value,
            due_on: due_on,
        })
        .await?;

        Ok(())
    }

    async fn update_values(&self, scope: TenantScope, id: u64, difference: &Difference) -> laravel::Result<()> {
        let difference = difference.clone();
        let mine = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(mine) {
            hrms_value: difference.hrms_value,
            source_value: difference.source_value,
        })
        .await?;

        Ok(())
    }

    async fn assign(&self, scope: TenantScope, id: u64, owner_sub: Option<&str>) -> laravel::Result<bool> {
        let open = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::resolved_at.is_null();
        let written = update!(Row::query().filter(open) {
            owner_sub: owner_sub.map(str::to_owned),
        })
        .await?;

        Ok(written > 0)
    }

    async fn settle(
        &self,
        scope: TenantScope,
        id: u64,
        resolution: &str,
        by_sub: Option<&str>,
    ) -> laravel::Result<bool> {
        let open = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::resolved_at.is_null();
        let written = update!(Row::query().filter(open) {
            resolution: Some(resolution.to_owned()),
            resolved_by_sub: by_sub.map(str::to_owned),
            resolved_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(written > 0)
    }
}
