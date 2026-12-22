//! Cash advance policy, advances and installments in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    CashAdvance as AdvanceRow, CashAdvanceInstallment as InstallmentRow, CashAdvancePolicy as PolicyRow,
};
use crate::domains::cash_advance::domain::repositories::CashAdvanceRepository;
use crate::domains::cash_advance::domain::{
    Advance, AdvanceStatus, Installment, InstallmentStatus, Payout, Planned, Policy,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCashAdvanceRepository;

impl CashAdvanceRepository for PostgresCashAdvanceRepository {
    async fn lock(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        let key = format!("cash_advance:{}:{employee_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn policy(&self, scope: TenantScope) -> laravel::Result<Policy> {
        let row = PolicyRow::query()
            .filter(PolicyRow::tenant_id.eq(scope.id()))
            .first()
            .await?;

        Ok(row.map_or_else(Policy::default, Policy::from))
    }

    async fn save_policy(&self, scope: TenantScope, policy: Policy) -> laravel::Result<()> {
        let written = update!(PolicyRow::query().filter(PolicyRow::tenant_id.eq(scope.id())) {
            ceiling_months: i32::from(policy.ceiling_months),
            max_tenor: i32::from(policy.max_tenor),
            max_open: i32::from(policy.max_open),
            min_service_months: i32::from(policy.min_service_months),
            deduction_percent: i32::from(policy.deduction_percent),
            interest_bps_per_year: i32::from(policy.interest_bps_per_year),
            max_interest_bps: i32::from(policy.max_interest_bps),
        })
        .await?;
        if written == 0 {
            create!(PolicyRow {
                tenant_id: scope.id(),
                ceiling_months: i32::from(policy.ceiling_months),
                max_tenor: i32::from(policy.max_tenor),
                max_open: i32::from(policy.max_open),
                min_service_months: i32::from(policy.min_service_months),
                deduction_percent: i32::from(policy.deduction_percent),
                interest_bps_per_year: i32::from(policy.interest_bps_per_year),
                max_interest_bps: i32::from(policy.max_interest_bps),
            })
            .await?;
        }

        Ok(())
    }

    async fn add(&self, scope: TenantScope, advance: Advance) -> laravel::Result<Advance> {
        let row = create!(AdvanceRow {
            tenant_id: scope.id(),
            employee_id: advance.employee_id,
            principal: advance.principal,
            tenor: i32::from(advance.tenor),
            interest_bps: i32::from(advance.interest_bps),
            interest_total: advance.interest_total,
            reason: advance.reason,
            status: advance.status,
            requested_by_sub: advance.requested_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Advance>> {
        let row = AdvanceRow::query()
            .filter(AdvanceRow::tenant_id.eq(scope.id()) & AdvanceRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Advance::from))
    }

    async fn of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Advance>> {
        let rows = AdvanceRow::query()
            .filter(AdvanceRow::tenant_id.eq(scope.id()) & AdvanceRow::employee_id.eq(employee_id))
            .order_by(AdvanceRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Advance::from).collect())
    }

    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<Advance>> {
        let rows = AdvanceRow::query()
            .filter(AdvanceRow::tenant_id.eq(scope.id()))
            .order_by(AdvanceRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Advance::from).collect())
    }

    async fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: AdvanceStatus,
        to: AdvanceStatus,
    ) -> laravel::Result<bool> {
        let held = AdvanceRow::tenant_id.eq(scope.id()) & AdvanceRow::id.eq(id) & AdvanceRow::status.eq(from);
        let written = update!(AdvanceRow::query().filter(held) {
            status: to,
        })
        .await?;

        Ok(written > 0)
    }

    async fn disburse(&self, scope: TenantScope, id: u64, payout: &Payout) -> laravel::Result<bool> {
        let held = AdvanceRow::tenant_id.eq(scope.id())
            & AdvanceRow::id.eq(id)
            & AdvanceRow::status.eq(AdvanceStatus::Approved);
        let written = update!(AdvanceRow::query().filter(held) {
            status: AdvanceStatus::Active,
            disbursed_on: Some(payout.on),
            disbursed_ref: Some(payout.reference.clone()),
            disbursed_by_sub: Some(payout.by_sub.clone()),
            interest_bps: i32::from(payout.interest_bps),
            interest_total: payout.interest_total,
        })
        .await?;

        Ok(written > 0)
    }

    async fn settle(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<bool> {
        let held =
            AdvanceRow::tenant_id.eq(scope.id()) & AdvanceRow::id.eq(id) & AdvanceRow::status.eq(AdvanceStatus::Active);
        let written = update!(AdvanceRow::query().filter(held) {
            status: AdvanceStatus::Settled,
            settled_on: Some(on),
        })
        .await?;

        Ok(written > 0)
    }

    async fn add_installments(&self, scope: TenantScope, advance_id: u64, rows: &[Planned]) -> laravel::Result<()> {
        for row in rows {
            create!(InstallmentRow {
                tenant_id: scope.id(),
                advance_id: advance_id,
                number: i32::try_from(row.number).unwrap_or(i32::MAX),
                period: row.period.clone(),
                amount: row.amount(),
                principal_part: row.principal,
                interest_part: row.interest,
                status: InstallmentStatus::Scheduled,
            })
            .await?;
        }

        Ok(())
    }

    async fn installments_of(&self, scope: TenantScope, advance_ids: &[u64]) -> laravel::Result<Vec<Installment>> {
        let rows = InstallmentRow::query()
            .filter(InstallmentRow::tenant_id.eq(scope.id()) & InstallmentRow::advance_id.is_in(advance_ids.to_vec()))
            .order_by(InstallmentRow::advance_id.asc())
            .order_by(InstallmentRow::number.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Installment::from).collect())
    }

    async fn installment(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Installment>> {
        let row = InstallmentRow::query()
            .filter(InstallmentRow::tenant_id.eq(scope.id()) & InstallmentRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Installment::from))
    }

    async fn due(&self, scope: TenantScope, through: &str) -> laravel::Result<Vec<Installment>> {
        let active = AdvanceRow::query()
            .filter(AdvanceRow::tenant_id.eq(scope.id()) & AdvanceRow::status.eq(AdvanceStatus::Active))
            .get()
            .await?;
        let ids: Vec<u64> = active.iter().map(|row| row.id).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = InstallmentRow::query()
            .filter(
                InstallmentRow::tenant_id.eq(scope.id())
                    & InstallmentRow::advance_id.is_in(ids)
                    & InstallmentRow::status.eq(InstallmentStatus::Scheduled)
                    & InstallmentRow::cutoff_id.is_null()
                    & InstallmentRow::period.le(through.to_owned()),
            )
            .order_by(InstallmentRow::period.asc())
            .order_by(InstallmentRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Installment::from).collect())
    }

    async fn set_installment(
        &self,
        scope: TenantScope,
        id: u64,
        from: InstallmentStatus,
        to: InstallmentStatus,
        note: Option<&str>,
    ) -> laravel::Result<bool> {
        let mut held =
            InstallmentRow::tenant_id.eq(scope.id()) & InstallmentRow::id.eq(id) & InstallmentRow::status.eq(from);
        // A scheduled installment a period has taken is that period's: a lock may have tied it since
        // it was read.
        if from == InstallmentStatus::Scheduled {
            held &= InstallmentRow::cutoff_id.is_null();
        }
        let written = update!(InstallmentRow::query().filter(held) {
            status: to,
            note: note.map(str::to_owned),
        })
        .await?;

        Ok(written > 0)
    }

    async fn attach(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        let held = InstallmentRow::tenant_id.eq(scope.id())
            & InstallmentRow::id.is_in(ids.to_vec())
            & InstallmentRow::status.eq(InstallmentStatus::Scheduled)
            & InstallmentRow::cutoff_id.is_null();

        update!(InstallmentRow::query().filter(held) {
            cutoff_id: Some(cutoff_id),
        })
        .await
    }

    async fn fail(&self, scope: TenantScope, ids: &[u64], cutoff_id: u64) -> laravel::Result<u64> {
        let held = InstallmentRow::tenant_id.eq(scope.id())
            & InstallmentRow::id.is_in(ids.to_vec())
            & InstallmentRow::status.eq(InstallmentStatus::Scheduled)
            & InstallmentRow::cutoff_id.is_null();

        update!(InstallmentRow::query().filter(held) {
            status: InstallmentStatus::Failed,
            cutoff_id: Some(cutoff_id),
        })
        .await
    }

    async fn detach(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<u64> {
        let carried = update!(InstallmentRow::query().filter(
            InstallmentRow::tenant_id.eq(scope.id())
                & InstallmentRow::cutoff_id.eq(cutoff_id)
                & InstallmentRow::status.eq(InstallmentStatus::Scheduled)
        ) {
            cutoff_id: None::<u64>,
        })
        .await?;
        let failed = update!(InstallmentRow::query().filter(
            InstallmentRow::tenant_id.eq(scope.id())
                & InstallmentRow::cutoff_id.eq(cutoff_id)
                & InstallmentRow::status.eq(InstallmentStatus::Failed)
        ) {
            status: InstallmentStatus::Scheduled,
            cutoff_id: None::<u64>,
        })
        .await?;

        Ok(carried + failed)
    }

    async fn deduct(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<u64>> {
        let held = InstallmentRow::tenant_id.eq(scope.id())
            & InstallmentRow::cutoff_id.eq(cutoff_id)
            & InstallmentRow::status.eq(InstallmentStatus::Scheduled);
        let rows = InstallmentRow::query().filter(held.clone()).get().await?;
        update!(InstallmentRow::query().filter(held) {
            status: InstallmentStatus::Deducted,
        })
        .await?;
        let mut advances: Vec<u64> = rows.into_iter().map(|row| row.advance_id).collect();
        advances.sort_unstable();
        advances.dedup();

        Ok(advances)
    }

    async fn reverse(&self, scope: TenantScope, cutoff_id: u64) -> laravel::Result<Vec<u64>> {
        let held = InstallmentRow::tenant_id.eq(scope.id())
            & InstallmentRow::cutoff_id.eq(cutoff_id)
            & InstallmentRow::status.eq(InstallmentStatus::Deducted);
        let rows = InstallmentRow::query().filter(held.clone()).get().await?;
        update!(InstallmentRow::query().filter(held) {
            status: InstallmentStatus::Scheduled,
        })
        .await?;
        let mut advances: Vec<u64> = rows.into_iter().map(|row| row.advance_id).collect();
        advances.sort_unstable();
        advances.dedup();

        Ok(advances)
    }

    async fn reactivate(&self, scope: TenantScope, ids: &[u64]) -> laravel::Result<u64> {
        let held = AdvanceRow::tenant_id.eq(scope.id())
            & AdvanceRow::id.is_in(ids.to_vec())
            & AdvanceRow::status.eq(AdvanceStatus::Settled);

        update!(AdvanceRow::query().filter(held) {
            status: AdvanceStatus::Active,
            settled_on: None::<laravel::time::civil::Date>,
        })
        .await
    }

    async fn next_number(&self, scope: TenantScope, advance_id: u64) -> laravel::Result<u32> {
        let rows = InstallmentRow::query()
            .filter(InstallmentRow::tenant_id.eq(scope.id()) & InstallmentRow::advance_id.eq(advance_id))
            .get()
            .await?;

        Ok(rows
            .iter()
            .map(|row| u32::try_from(row.number).unwrap_or(0))
            .max()
            .unwrap_or(0)
            + 1)
    }

    async fn all_done(&self, scope: TenantScope, advance_id: u64) -> laravel::Result<bool> {
        let rows = InstallmentRow::query()
            .filter(InstallmentRow::tenant_id.eq(scope.id()) & InstallmentRow::advance_id.eq(advance_id))
            .get()
            .await?;

        Ok(!rows.is_empty()
            && rows.iter().all(|row| {
                matches!(
                    row.status,
                    InstallmentStatus::Deducted | InstallmentStatus::Waived | InstallmentStatus::Settled
                )
            }))
    }
}
