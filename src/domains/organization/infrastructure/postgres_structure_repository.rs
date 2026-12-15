//! Departments and positions in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};

use super::records::{Department as DepartmentRow, Position as PositionRow};
use crate::domains::organization::domain::repositories::StructureRepository;
use crate::domains::organization::domain::{Department, DepartmentDetails, Position, PositionDetails};
use crate::shared::tenancy::TenantScope;

pub struct PostgresStructureRepository;

/// The forms bound both well inside an `i32`.
fn small(number: i64) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

impl StructureRepository for PostgresStructureRepository {
    async fn lock(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = format!("organization:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn departments(&self, scope: TenantScope) -> laravel::Result<Vec<Department>> {
        let rows = DepartmentRow::query()
            .filter(DepartmentRow::tenant_id.eq(scope.id()))
            .order_by(DepartmentRow::name.asc())
            .order_by(DepartmentRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Department::from).collect())
    }

    async fn add_department(&self, scope: TenantScope, details: &DepartmentDetails) -> laravel::Result<Department> {
        let details = details.clone();
        let row = create!(DepartmentRow {
            tenant_id: scope.id(),
            code: details.code,
            name: details.name,
            parent_id: details.parent_id,
            head_employee_id: details.head_employee_id,
        })
        .await?;

        Ok(row.into())
    }

    async fn update_department(&self, scope: TenantScope, id: u64, details: &DepartmentDetails) -> laravel::Result<()> {
        let details = details.clone();
        let row = DepartmentRow::tenant_id.eq(scope.id()) & DepartmentRow::id.eq(id);
        update!(DepartmentRow::query().filter(row) {
            code: details.code,
            name: details.name,
            parent_id: details.parent_id,
            head_employee_id: details.head_employee_id,
        })
        .await?;

        Ok(())
    }

    async fn archive_department(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = DepartmentRow::tenant_id.eq(scope.id()) & DepartmentRow::id.eq(id);
        update!(DepartmentRow::query().filter(row) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn positions(&self, scope: TenantScope) -> laravel::Result<Vec<Position>> {
        let rows = PositionRow::query()
            .filter(PositionRow::tenant_id.eq(scope.id()))
            .order_by(PositionRow::level.desc())
            .order_by(PositionRow::title.asc())
            .order_by(PositionRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Position::from).collect())
    }

    async fn add_position(&self, scope: TenantScope, details: &PositionDetails) -> laravel::Result<Position> {
        let details = details.clone();
        let row = create!(PositionRow {
            tenant_id: scope.id(),
            code: details.code,
            title: details.title,
            level: small(details.level),
            department_id: details.department_id,
            quota: details.quota.map(small),
        })
        .await?;

        Ok(row.into())
    }

    async fn update_position(&self, scope: TenantScope, id: u64, details: &PositionDetails) -> laravel::Result<()> {
        let details = details.clone();
        let row = PositionRow::tenant_id.eq(scope.id()) & PositionRow::id.eq(id);
        update!(PositionRow::query().filter(row) {
            code: details.code,
            title: details.title,
            level: small(details.level),
            department_id: details.department_id,
            quota: details.quota.map(small),
        })
        .await?;

        Ok(())
    }

    async fn archive_position(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = PositionRow::tenant_id.eq(scope.id()) & PositionRow::id.eq(id);
        update!(PositionRow::query().filter(row) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }
}
