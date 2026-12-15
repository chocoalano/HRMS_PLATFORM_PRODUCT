//! Shift swaps in PostgreSQL.

use laravel::model::{create, update};

use super::records::ShiftSwap as Row;
use crate::domains::attendance::domain::repositories::SwapRepository;
use crate::domains::attendance::domain::{Swap, SwapStatus};
use crate::shared::tenancy::TenantScope;

pub struct PostgresSwapRepository;

impl SwapRepository for PostgresSwapRepository {
    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Swap>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Swap::from))
    }

    async fn add(&self, scope: TenantScope, swap: Swap) -> laravel::Result<Swap> {
        let row = create!(Row {
            tenant_id: scope.id(),
            requester_id: swap.requester.employee_id,
            requester_entry_id: swap.requester.entry_id,
            requester_date: swap.requester.date,
            colleague_id: swap.colleague.employee_id,
            colleague_entry_id: swap.colleague.entry_id,
            colleague_date: swap.colleague.date,
            reason: swap.reason,
            status: swap.status,
            requested_by_sub: swap.requested_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Swap>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .filter(Row::requester_id.eq(employee_id) | Row::colleague_id.eq(employee_id))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Swap::from).collect())
    }

    async fn open(&self, scope: TenantScope) -> laravel::Result<Vec<Swap>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .filter(Row::status.eq(SwapStatus::Asked) | Row::status.eq(SwapStatus::Agreed))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Swap::from).collect())
    }

    async fn settle(
        &self,
        scope: TenantScope,
        id: u64,
        from: SwapStatus,
        to: SwapStatus,
        by_sub: &str,
        note: Option<&str>,
    ) -> laravel::Result<bool> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::status.eq(from);
        let changed = update!(Row::query().filter(row) {
            status: to,
            decided_by_sub: Some(by_sub.to_owned()),
            decided_at: Some(laravel::now().timestamp()),
            decision_note: note.map(str::to_owned),
        })
        .await?;

        Ok(changed > 0)
    }
}
