//! Employment changes in PostgreSQL.

use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::records::EmploymentChange as Row;
use crate::domains::employees::domain::repositories::EmploymentRepository;
use crate::domains::employees::domain::{EmploymentChange, EmploymentTerms};
use crate::domains::organization::Approval;
use crate::shared::tenancy::TenantScope;

pub struct PostgresEmploymentRepository;

impl EmploymentRepository for PostgresEmploymentRepository {
    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<EmploymentChange>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .order_by(Row::effective_date.desc())
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(EmploymentChange::from).collect())
    }

    async fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        terms: &EmploymentTerms,
        recorded_by: &str,
        approval: Approval,
    ) -> laravel::Result<EmploymentChange> {
        let terms = terms.clone();
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_id: employee_id,
            employment_type: terms.employment_type,
            position: terms.position,
            department: terms.department,
            contract_end: terms.contract_end,
            effective_date: terms.effective_date,
            reason: terms.reason,
            recorded_by_sub: recorded_by,
            affects_salary: terms.affects_salary,
            document_id: terms.document_id,
            never_started: terms.never_started,
            movement: terms.movement,
            branch_id: terms.branch_id,
            branch: terms.branch,
            manager_id: terms.manager_id,
            approval: approval,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<EmploymentChange>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(EmploymentChange::from))
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<EmploymentChange>> {
        let pending = Row::tenant_id.eq(scope.id()) & Row::approval.eq(Approval::Pending);
        let rows = Row::query()
            .filter(pending & Row::cancelled_at.is_null())
            .order_by(Row::effective_date.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(EmploymentChange::from).collect())
    }

    async fn decided(&self, scope: TenantScope, limit: u64) -> laravel::Result<Vec<EmploymentChange>> {
        let decided = Row::tenant_id.eq(scope.id()) & Row::decided_at.is_not_null();
        let rows = Row::query()
            .filter(decided)
            .order_by(Row::decided_at.desc())
            .order_by(Row::id.desc())
            .limit(limit)
            .get()
            .await?;

        Ok(rows.into_iter().map(EmploymentChange::from).collect())
    }

    async fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        approval: Approval,
        decided_by: &str,
        note: Option<&str>,
        route_snapshot: Option<&str>,
    ) -> laravel::Result<()> {
        let pending = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::approval.eq(Approval::Pending);
        update!(Row::query().filter(pending) {
            approval: approval,
            decided_by_sub: Some(decided_by.to_owned()),
            decided_at: Some(laravel::now().timestamp()),
            decision_note: note.map(str::to_owned),
            route_snapshot: route_snapshot.map(str::to_owned),
        })
        .await?;

        Ok(())
    }

    async fn due(&self, scope: TenantScope, today: Date) -> laravel::Result<Vec<EmploymentChange>> {
        let waiting = Row::tenant_id.eq(scope.id())
            & Row::approval.eq(Approval::Approved)
            & Row::applied_at.is_null()
            & Row::cancelled_at.is_null();
        let rows = Row::query()
            .filter(waiting & Row::effective_date.le(today))
            .order_by(Row::effective_date.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(EmploymentChange::from).collect())
    }

    async fn kept(&self, scope: TenantScope) -> laravel::Result<Vec<EmploymentChange>> {
        let kept = Row::tenant_id.eq(scope.id()) & Row::cancelled_at.is_null();
        let rows = Row::query().filter(kept).get().await?;

        Ok(rows.into_iter().map(EmploymentChange::from).collect())
    }

    async fn applied(&self, scope: TenantScope) -> laravel::Result<Vec<EmploymentChange>> {
        let applied = Row::tenant_id.eq(scope.id()) & Row::applied_at.is_not_null() & Row::cancelled_at.is_null();
        let rows = Row::query().filter(applied).get().await?;

        Ok(rows.into_iter().map(EmploymentChange::from).collect())
    }

    async fn redate(&self, scope: TenantScope, id: u64, day: Date) -> laravel::Result<bool> {
        let waiting = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::applied_at.is_null();
        let written = update!(Row::query().filter(waiting & Row::cancelled_at.is_null()) {
            effective_date: day,
        })
        .await?;

        Ok(written > 0)
    }

    async fn mark_applied(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let waiting = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::applied_at.is_null();
        let written = update!(Row::query().filter(waiting & Row::cancelled_at.is_null()) {
            applied_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(written > 0)
    }

    async fn cancel(&self, scope: TenantScope, id: u64, reason: &str) -> laravel::Result<bool> {
        let waiting = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::applied_at.is_null();
        let cancelled_at: Timestamp = laravel::now().timestamp();
        let written = update!(Row::query().filter(waiting & Row::cancelled_at.is_null()) {
            cancelled_at: Some(cancelled_at),
            cancel_reason: Some(reason.to_owned()),
        })
        .await?;

        Ok(written > 0)
    }
}
