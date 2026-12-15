//! Reporting lines and delegations in PostgreSQL.

use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{ApprovalDelegation as DelegationRow, ReportingLine as LineRow};
use crate::domains::organization::domain::repositories::ReportingRepository;
use crate::domains::organization::domain::{Approval, Delegation, NewDelegation, NewLine, ReportingLine};
use crate::shared::tenancy::TenantScope;

pub struct PostgresReportingRepository;

impl ReportingRepository for PostgresReportingRepository {
    async fn lines(&self, scope: TenantScope) -> laravel::Result<Vec<ReportingLine>> {
        let rows = LineRow::query()
            .filter(LineRow::tenant_id.eq(scope.id()))
            .order_by(LineRow::effective_from.asc())
            .order_by(LineRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(ReportingLine::from).collect())
    }

    async fn add_line(
        &self,
        scope: TenantScope,
        line: &NewLine,
        recorded_by: &str,
        prorate: bool,
    ) -> laravel::Result<ReportingLine> {
        let line = line.clone();
        let row = create!(LineRow {
            tenant_id: scope.id(),
            employee_id: line.employee_id,
            manager_id: line.manager_id,
            kind: line.kind,
            effective_from: line.effective_from,
            reason: line.reason,
            recorded_by_sub: recorded_by,
            approval: Approval::Pending,
            prorate: prorate,
        })
        .await?;

        Ok(row.into())
    }

    async fn decide_line(
        &self,
        scope: TenantScope,
        id: u64,
        approval: Approval,
        until: Option<Date>,
        decided_by: &str,
        note: Option<&str>,
    ) -> laravel::Result<()> {
        let row = LineRow::tenant_id.eq(scope.id()) & LineRow::id.eq(id);
        update!(LineRow::query().filter(row) {
            approval: approval,
            effective_to: until,
            decided_by_sub: Some(decided_by.to_owned()),
            decided_at: Some(laravel::now().timestamp()),
            decision_note: note.map(str::to_owned),
        })
        .await?;

        Ok(())
    }

    async fn set_until(&self, scope: TenantScope, id: u64, last: Option<Date>) -> laravel::Result<()> {
        let row = LineRow::tenant_id.eq(scope.id()) & LineRow::id.eq(id);
        update!(LineRow::query().filter(row) {
            effective_to: last,
        })
        .await?;

        Ok(())
    }

    async fn delegations(&self, scope: TenantScope) -> laravel::Result<Vec<Delegation>> {
        let rows = DelegationRow::query()
            .filter(DelegationRow::tenant_id.eq(scope.id()))
            .order_by(DelegationRow::starts_on.asc())
            .order_by(DelegationRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Delegation::from).collect())
    }

    async fn add_delegation(
        &self,
        scope: TenantScope,
        delegation: &NewDelegation,
        created_by: &str,
    ) -> laravel::Result<Delegation> {
        let delegation = delegation.clone();
        let row = create!(DelegationRow {
            tenant_id: scope.id(),
            manager_id: delegation.manager_id,
            delegate_id: delegation.delegate_id,
            starts_on: delegation.starts_on,
            ends_on: delegation.ends_on,
            reason: delegation.reason,
            created_by_sub: created_by,
        })
        .await?;

        Ok(row.into())
    }

    async fn revoke_delegation(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = DelegationRow::tenant_id.eq(scope.id()) & DelegationRow::id.eq(id);
        update!(DelegationRow::query().filter(row) {
            revoked_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }
}
