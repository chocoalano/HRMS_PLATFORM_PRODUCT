//! Corrections in PostgreSQL.

use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::records::AttendanceCorrection as Row;
use crate::domains::attendance::domain::repositories::CorrectionRepository;
use crate::domains::attendance::domain::{Correction, CorrectionStatus};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCorrectionRepository;

impl CorrectionRepository for PostgresCorrectionRepository {
    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Correction>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Correction::from))
    }

    async fn with_evidence_before(&self, scope: TenantScope, before: Timestamp) -> laravel::Result<Vec<Correction>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::created_at.lt(before))
            .filter(Row::evidence_path.is_not_null() & Row::status.ne(CorrectionStatus::Pending))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Correction::from).collect())
    }

    async fn evidence_removed(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            evidence_path: None,
            evidence_name: None,
        })
        .await?;

        Ok(())
    }

    async fn add(&self, scope: TenantScope, correction: Correction) -> laravel::Result<Correction> {
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_id: correction.employee_id,
            work_date: correction.work_date,
            roster_entry_id: correction.roster_entry_id,
            clock_in: correction.clock_in,
            clock_out: correction.clock_out,
            reason: correction.reason,
            evidence_path: correction.evidence_path,
            evidence_name: correction.evidence_name,
            status: correction.status,
            requested_by_sub: correction.requested_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn of(&self, scope: TenantScope, employee_id: u64, from: Date, to: Date) -> laravel::Result<Vec<Correction>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .filter(Row::work_date.ge(from) & Row::work_date.le(to))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Correction::from).collect())
    }

    async fn between(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<Correction>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .filter(Row::work_date.ge(from) & Row::work_date.le(to))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Correction::from).collect())
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<Correction>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::status.eq(CorrectionStatus::Pending))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Correction::from).collect())
    }

    async fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        status: CorrectionStatus,
        by_sub: &str,
        note: Option<&str>,
    ) -> laravel::Result<bool> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::status.eq(CorrectionStatus::Pending);
        let changed = update!(Row::query().filter(row) {
            status: status,
            decided_by_sub: Some(by_sub.to_owned()),
            decided_at: Some(laravel::now().timestamp()),
            decision_note: note.map(str::to_owned),
        })
        .await?;

        Ok(changed > 0)
    }
}
