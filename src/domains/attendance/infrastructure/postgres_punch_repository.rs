//! Punches in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::records::Punch as PunchRow;
use crate::domains::attendance::domain::repositories::PunchRepository;
use crate::domains::attendance::domain::{Punch, Review};
use crate::shared::tenancy::TenantScope;

pub struct PostgresPunchRepository;

impl PunchRepository for PostgresPunchRepository {
    async fn has_any(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<bool> {
        PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::employee_id.eq(employee_id))
            .exists()
            .await
    }

    async fn with_selfie_before(&self, scope: TenantScope, before: Timestamp) -> laravel::Result<Vec<Punch>> {
        let rows = PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::received_at.lt(before))
            .filter(PunchRow::selfie_path.is_not_null())
            .order_by(PunchRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Punch::from).collect())
    }

    async fn selfie_removed(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = PunchRow::tenant_id.eq(scope.id()) & PunchRow::id.eq(id);
        update!(PunchRow::query().filter(row) {
            selfie_path: None,
            selfie_purged_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn dated_before(&self, scope: TenantScope, day: Date) -> laravel::Result<Vec<Punch>> {
        let rows = PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::work_date.lt(day))
            .order_by(PunchRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Punch::from).collect())
    }

    async fn remove_dated_before(&self, scope: TenantScope, day: Date) -> laravel::Result<()> {
        PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::work_date.lt(day))
            .delete()
            .await?;

        Ok(())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Punch>> {
        let row = PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Punch::from))
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<Punch>> {
        let rows = PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::review.eq(Review::Pending))
            .order_by(PunchRow::received_at.asc())
            .order_by(PunchRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Punch::from).collect())
    }

    async fn release(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let row = PunchRow::tenant_id.eq(scope.id()) & PunchRow::id.eq(id) & PunchRow::review.eq(Review::Pending);
        let changed = update!(PunchRow::query().filter(row) {
            review: Review::None,
        })
        .await?;

        Ok(changed > 0)
    }

    async fn review(
        &self,
        scope: TenantScope,
        id: u64,
        review: Review,
        by_sub: &str,
        note: Option<&str>,
    ) -> laravel::Result<bool> {
        let row = PunchRow::tenant_id.eq(scope.id()) & PunchRow::id.eq(id) & PunchRow::review.eq(Review::Pending);
        let changed = update!(PunchRow::query().filter(row) {
            review: review,
            reviewed_by_sub: Some(by_sub.to_owned()),
            reviewed_at: Some(laravel::now().timestamp()),
            review_note: note.map(str::to_owned),
        })
        .await?;

        Ok(changed > 0)
    }

    async fn lock(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        let key = format!("attendance:{}:{employee_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn by_key(&self, scope: TenantScope, employee_id: u64, client_key: &str) -> laravel::Result<Option<Punch>> {
        let row = PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::employee_id.eq(employee_id))
            .filter(PunchRow::client_key.eq(client_key))
            .first()
            .await?;

        Ok(row.map(Punch::from))
    }

    async fn add(&self, scope: TenantScope, punch: Punch) -> laravel::Result<Punch> {
        let row = create!(PunchRow {
            tenant_id: scope.id(),
            employee_id: punch.employee_id,
            direction: punch.direction,
            source: punch.source,
            received_at: punch.received_at,
            device_at: punch.device_at,
            work_date: punch.work_date,
            roster_entry_id: punch.roster_entry_id,
            site_id: punch.site_id,
            latitude: punch.point.latitude,
            longitude: punch.point.longitude,
            accuracy_m: punch.accuracy_m,
            distance_m: i32::try_from(punch.distance_m).unwrap_or(i32::MAX),
            outside: punch.outside,
            unscheduled: punch.unscheduled,
            low_accuracy: punch.low_accuracy,
            mocked: punch.mocked,
            ip: punch.connection.ip.map(|ip| ip.to_string()),
            wifi_ssid: punch.connection.ssid,
            wifi_bssid: punch.connection.bssid,
            on_network: punch.on_network,
            kiosk_id: punch.kiosk_id,
            face_status: punch.face.map(|face| face.status),
            face_similarity: punch.face.and_then(|face| face.similarity),
            reason: punch.reason,
            review: punch.review,
            selfie_path: punch.selfie_path,
            client_key: punch.client_key,
        })
        .await?;

        Ok(row.into())
    }

    async fn of(&self, scope: TenantScope, employee_id: u64, from: Date, to: Date) -> laravel::Result<Vec<Punch>> {
        let rows = PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()) & PunchRow::employee_id.eq(employee_id))
            .filter(PunchRow::work_date.ge(from) & PunchRow::work_date.le(to))
            .order_by(PunchRow::received_at.asc())
            .order_by(PunchRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Punch::from).collect())
    }

    async fn between(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Vec<Punch>> {
        let rows = PunchRow::query()
            .filter(PunchRow::tenant_id.eq(scope.id()))
            .filter(PunchRow::work_date.ge(from) & PunchRow::work_date.le(to))
            .order_by(PunchRow::received_at.asc())
            .order_by(PunchRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Punch::from).collect())
    }
}
