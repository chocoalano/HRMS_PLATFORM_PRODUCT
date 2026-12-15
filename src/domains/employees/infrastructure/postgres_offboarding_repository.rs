//! What has been confirmed about those who left, in PostgreSQL.

use laravel::model::create;

use super::records::OffboardingTick as Row;
use crate::domains::employees::domain::repositories::OffboardingRepository;
use crate::domains::employees::domain::{OffboardingItem, Tick};
use crate::shared::tenancy::TenantScope;

pub struct PostgresOffboardingRepository;

impl OffboardingRepository for PostgresOffboardingRepository {
    async fn ticks(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Tick>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| Tick {
                item: row.item.clone(),
                by: row.ticked_by.clone(),
                at: row.created_at,
            })
            .collect())
    }

    async fn tick(
        &self,
        scope: TenantScope,
        employee_id: u64,
        item: OffboardingItem,
        by_sub: &str,
        by_name: &str,
    ) -> laravel::Result<bool> {
        let ticked = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id) & Row::item.eq(item.as_str()))
            .exists()
            .await?;
        if ticked {
            return Ok(false);
        }
        create!(Row {
            tenant_id: scope.id(),
            employee_id: employee_id,
            item: item.as_str(),
            ticked_by_sub: by_sub,
            ticked_by: by_name,
        })
        .await?;

        Ok(true)
    }

    async fn untick(&self, scope: TenantScope, employee_id: u64, item: OffboardingItem) -> laravel::Result<bool> {
        let removed = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id) & Row::item.eq(item.as_str()))
            .delete()
            .await?;

        Ok(removed > 0)
    }

    async fn clear(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .delete()
            .await?;

        Ok(())
    }
}
