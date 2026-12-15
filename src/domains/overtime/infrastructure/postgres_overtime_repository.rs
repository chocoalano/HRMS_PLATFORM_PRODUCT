//! Overtime rules and requests in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{OvertimeRequest as RequestRow, OvertimeRule};
use crate::domains::overtime::domain::repositories::OvertimeRepository;
use crate::domains::overtime::domain::{OvertimeRequest, OvertimeRules, OvertimeStatus};
use crate::shared::tenancy::TenantScope;

pub struct PostgresOvertimeRepository;

impl OvertimeRepository for PostgresOvertimeRepository {
    async fn lock(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        let key = format!("overtime:{}:{employee_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn rules(&self, scope: TenantScope) -> laravel::Result<OvertimeRules> {
        let row = OvertimeRule::query()
            .filter(OvertimeRule::tenant_id.eq(scope.id()))
            .first()
            .await?;

        Ok(OvertimeRules {
            exempt_from_level: row.and_then(|row| row.exempt_from_level),
        })
    }

    async fn save_rules(&self, scope: TenantScope, rules: OvertimeRules) -> laravel::Result<()> {
        let written = update!(OvertimeRule::query().filter(OvertimeRule::tenant_id.eq(scope.id())) {
            exempt_from_level: rules.exempt_from_level,
        })
        .await?;
        if written == 0 {
            create!(OvertimeRule {
                tenant_id: scope.id(),
                exempt_from_level: rules.exempt_from_level,
            })
            .await?;
        }

        Ok(())
    }

    async fn add(&self, scope: TenantScope, request: OvertimeRequest) -> laravel::Result<OvertimeRequest> {
        let row = create!(RequestRow {
            tenant_id: scope.id(),
            employee_id: request.employee_id,
            work_date: request.work_date,
            start_minute: i32::from(request.start_minute),
            end_minute: i32::from(request.end_minute),
            reason: request.reason,
            status: request.status,
            requested_by_sub: request.requested_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<OvertimeRequest>> {
        let row = RequestRow::query()
            .filter(RequestRow::tenant_id.eq(scope.id()) & RequestRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(OvertimeRequest::from))
    }

    async fn between(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<OvertimeRequest>> {
        let rows = RequestRow::query()
            .filter(
                RequestRow::tenant_id.eq(scope.id()) & RequestRow::work_date.ge(from) & RequestRow::work_date.le(to),
            )
            .order_by(RequestRow::work_date.asc())
            .order_by(RequestRow::start_minute.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(OvertimeRequest::from).collect())
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<OvertimeRequest>> {
        let rows = RequestRow::query()
            .filter(RequestRow::tenant_id.eq(scope.id()) & RequestRow::status.eq(OvertimeStatus::Pending))
            .order_by(RequestRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(OvertimeRequest::from).collect())
    }

    async fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: OvertimeStatus,
        to: OvertimeStatus,
    ) -> laravel::Result<bool> {
        let held = RequestRow::tenant_id.eq(scope.id()) & RequestRow::id.eq(id) & RequestRow::status.eq(from);
        let written = update!(RequestRow::query().filter(held) {
            status: to,
        })
        .await?;

        Ok(written > 0)
    }
}
