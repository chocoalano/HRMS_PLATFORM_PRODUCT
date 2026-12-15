//! The company's things in employees' hands, in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{CompanyAsset as Item, EmployeeAsset as Row};
use crate::domains::employees::domain::repositories::AssetRepository;
use crate::domains::employees::domain::{Asset, AssetDetails, AssetStatus, CompanyAsset, Handover};
use crate::shared::tenancy::TenantScope;

pub struct PostgresAssetRepository;

impl AssetRepository for PostgresAssetRepository {
    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Asset>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .order_by(Row::handed_over_on.desc())
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Asset::from).collect())
    }

    async fn unreturned(&self, scope: TenantScope) -> laravel::Result<Vec<(u64, Asset)>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::returned_on.is_null())
            .order_by(Row::handed_over_on.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| (row.employee_id, Asset::from(row)))
            .collect())
    }

    async fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        item: &CompanyAsset,
        handover: &Handover,
        recorded_by: &str,
    ) -> laravel::Result<Asset> {
        let handover = handover.clone();
        let details = item.details.clone();
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_id: employee_id,
            company_asset_id: Some(item.id),
            kind: details.kind,
            name: details.name,
            serial: details.serial,
            condition: handover.condition,
            handed_over_on: handover.handed_over_on,
            recorded_by_sub: recorded_by,
        })
        .await?;

        Ok(row.into())
    }

    async fn take_inventory(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = format!("asset-inventory:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn inventory(&self, scope: TenantScope) -> laravel::Result<Vec<CompanyAsset>> {
        let rows = Item::query()
            .filter(Item::tenant_id.eq(scope.id()))
            .order_by(Item::code.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(CompanyAsset::from).collect())
    }

    async fn register(
        &self,
        scope: TenantScope,
        code: &str,
        details: &AssetDetails,
        status: AssetStatus,
    ) -> laravel::Result<CompanyAsset> {
        let details = details.clone();
        let row = create!(Item {
            tenant_id: scope.id(),
            code: code,
            kind: details.kind,
            name: details.name,
            serial: details.serial,
            status: status,
        })
        .await?;

        Ok(row.into())
    }

    async fn update_item(
        &self,
        scope: TenantScope,
        id: u64,
        details: &AssetDetails,
        status: AssetStatus,
    ) -> laravel::Result<()> {
        let details = details.clone();
        let mine = Item::tenant_id.eq(scope.id()) & Item::id.eq(id);
        update!(Item::query().filter(mine) {
            kind: details.kind,
            name: details.name,
            serial: details.serial,
            status: status,
        })
        .await?;

        Ok(())
    }

    async fn set_status(&self, scope: TenantScope, id: u64, status: AssetStatus) -> laravel::Result<()> {
        let mine = Item::tenant_id.eq(scope.id()) & Item::id.eq(id);
        update!(Item::query().filter(mine) { status: status }).await?;

        Ok(())
    }

    async fn take_back(&self, scope: TenantScope, id: u64, on: Date, condition: Option<&str>) -> laravel::Result<bool> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::returned_on.is_null();
        let written = update!(Row::query().filter(held) {
            returned_on: Some(on),
            return_condition: condition.map(str::to_owned),
        })
        .await?;

        Ok(written > 0)
    }
}
