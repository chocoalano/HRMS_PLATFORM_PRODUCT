//! Sites and assignments in PostgreSQL.

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{AttendanceNetworkSetting, AttendanceSite, SiteAssignment};
use crate::domains::attendance::domain::repositories::SiteRepository;
use crate::domains::attendance::domain::{Assignment, Site, SiteDetails};
use crate::shared::tenancy::TenantScope;

pub struct PostgresSiteRepository;

impl SiteRepository for PostgresSiteRepository {
    async fn lock(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = format!("attendance:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn sites(&self, scope: TenantScope) -> laravel::Result<Vec<Site>> {
        let rows = AttendanceSite::query()
            .filter(AttendanceSite::tenant_id.eq(scope.id()))
            .order_by(AttendanceSite::name.asc())
            .order_by(AttendanceSite::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Site::from).collect())
    }

    async fn add(&self, scope: TenantScope, details: &SiteDetails) -> laravel::Result<Site> {
        let details = details.clone();
        let row = create!(AttendanceSite {
            tenant_id: scope.id(),
            name: details.name,
            branch_id: details.branch_id,
            latitude: details.point.latitude,
            longitude: details.point.longitude,
            radius_m: details.radius_m.cast_signed(),
            zone: details.zone,
            allowed_networks: Some(details.network.addresses),
            wifi_networks: Some(Json(details.network.wifi)),
            network_rule: details.network.rule,
        })
        .await?;

        Ok(row.into())
    }

    async fn update(&self, scope: TenantScope, id: u64, details: &SiteDetails) -> laravel::Result<()> {
        let row = AttendanceSite::tenant_id.eq(scope.id()) & AttendanceSite::id.eq(id);
        update!(AttendanceSite::query().filter(row) {
            name: details.name.clone(),
            branch_id: details.branch_id,
            latitude: details.point.latitude,
            longitude: details.point.longitude,
            radius_m: details.radius_m.cast_signed(),
            zone: details.zone,
            allowed_networks: Some(details.network.addresses.clone()),
            wifi_networks: Some(Json(details.network.wifi.clone())),
            network_rule: details.network.rule,
        })
        .await?;

        Ok(())
    }

    async fn archive(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = AttendanceSite::tenant_id.eq(scope.id()) & AttendanceSite::id.eq(id);
        update!(AttendanceSite::query().filter(row) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn company_networks(&self, scope: TenantScope) -> laravel::Result<String> {
        let row = AttendanceNetworkSetting::query()
            .filter(AttendanceNetworkSetting::tenant_id.eq(scope.id()))
            .first()
            .await?;

        Ok(row.and_then(|row| row.allowed_networks).unwrap_or_default())
    }

    async fn set_company_networks(&self, scope: TenantScope, addresses: &str) -> laravel::Result<()> {
        let held = AttendanceNetworkSetting::query()
            .filter(AttendanceNetworkSetting::tenant_id.eq(scope.id()))
            .first()
            .await?;
        match held {
            Some(held) => {
                let row = AttendanceNetworkSetting::id.eq(held.id);
                update!(AttendanceNetworkSetting::query().filter(row) {
                    allowed_networks: Some(addresses.to_owned()),
                })
                .await?;
            }
            None => {
                create!(AttendanceNetworkSetting {
                    tenant_id: scope.id(),
                    allowed_networks: Some(addresses.to_owned()),
                })
                .await?;
            }
        }

        Ok(())
    }

    async fn assignments(&self, scope: TenantScope) -> laravel::Result<Vec<Assignment>> {
        let rows = SiteAssignment::query()
            .filter(SiteAssignment::tenant_id.eq(scope.id()))
            .order_by(SiteAssignment::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Assignment::from).collect())
    }

    async fn assign(
        &self,
        scope: TenantScope,
        employee_id: u64,
        site_id: u64,
        flexible: bool,
        starts_on: Date,
    ) -> laravel::Result<Assignment> {
        let row = create!(SiteAssignment {
            tenant_id: scope.id(),
            employee_id: employee_id,
            site_id: site_id,
            flexible: flexible,
            starts_on: starts_on,
        })
        .await?;

        Ok(row.into())
    }

    async fn end(&self, scope: TenantScope, id: u64, last: Date) -> laravel::Result<()> {
        let row = SiteAssignment::tenant_id.eq(scope.id()) & SiteAssignment::id.eq(id);
        update!(SiteAssignment::query().filter(row) {
            ends_on: Some(last),
        })
        .await?;

        Ok(())
    }
}
