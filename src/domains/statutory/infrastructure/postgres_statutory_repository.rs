//! The statutory tables in PostgreSQL.

use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    StatutoryExclusion as ExclusionRow, StatutoryProfile as ProfileRow, StatutoryRate as RateRow,
    StatutorySetting as SettingRow, ThrEvent as EventRow,
};
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{ContributionKind, Exclusion, Profile, Rate, RateKind, Settings, ThrEvent};
use crate::shared::tenancy::TenantScope;

pub struct PostgresStatutoryRepository;

impl StatutoryRepository for PostgresStatutoryRepository {
    async fn settings(&self, scope: TenantScope) -> laravel::Result<Settings> {
        let row = SettingRow::query()
            .filter(SettingRow::tenant_id.eq(scope.id()))
            .first()
            .await?;

        Ok(row.map(Settings::from).unwrap_or_default())
    }

    async fn save_settings(&self, scope: TenantScope, settings: Settings) -> laravel::Result<()> {
        let written = update!(SettingRow::query().filter(SettingRow::tenant_id.eq(scope.id())) {
            enabled: settings.enabled,
            risk_class: i32::from(settings.risk_class),
        })
        .await?;
        if written == 0 {
            create!(SettingRow {
                tenant_id: scope.id(),
                enabled: settings.enabled,
                risk_class: i32::from(settings.risk_class),
            })
            .await?;
        }

        Ok(())
    }

    async fn rates(&self, scope: TenantScope) -> laravel::Result<Vec<Rate>> {
        let rows = RateRow::query()
            .filter(RateRow::tenant_id.eq(scope.id()))
            .order_by(RateRow::effective_from.asc())
            .order_by(RateRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Rate::from).collect())
    }

    async fn rate_exists(&self, scope: TenantScope, kind: RateKind, code: &str, from: Date) -> laravel::Result<bool> {
        let row = RateRow::query()
            .filter(
                RateRow::tenant_id.eq(scope.id())
                    & RateRow::kind.eq(kind)
                    & RateRow::code.eq(code)
                    & RateRow::effective_from.eq(from),
            )
            .first()
            .await?;

        Ok(row.is_some())
    }

    async fn add_rates(&self, scope: TenantScope, rows: &[Rate], by_sub: &str) -> laravel::Result<()> {
        for row in rows {
            create!(RateRow {
                tenant_id: scope.id(),
                kind: row.kind,
                code: row.code.clone(),
                effective_from: row.effective_from,
                lower: row.lower,
                upper: row.upper,
                value: row.value,
                source: row.source.clone(),
                verified: row.verified,
                note: row.note.clone(),
                created_by_sub: by_sub.to_owned(),
            })
            .await?;
        }

        Ok(())
    }

    async fn exclusions(&self, scope: TenantScope) -> laravel::Result<Vec<Exclusion>> {
        let rows = ExclusionRow::query()
            .filter(ExclusionRow::tenant_id.eq(scope.id()))
            .order_by(ExclusionRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Exclusion::from).collect())
    }

    async fn profiles(&self, scope: TenantScope) -> laravel::Result<Vec<Profile>> {
        let rows = ProfileRow::query()
            .filter(ProfileRow::tenant_id.eq(scope.id()))
            .get()
            .await?;

        Ok(rows.into_iter().map(Profile::from).collect())
    }

    async fn save_employee(
        &self,
        scope: TenantScope,
        profile: Profile,
        exclusions: &[(ContributionKind, String)],
        by_sub: &str,
    ) -> laravel::Result<()> {
        let held = ProfileRow::tenant_id.eq(scope.id()) & ProfileRow::employee_id.eq(profile.employee_id);
        let written = update!(ProfileRow::query().filter(held) {
            tax_borne: profile.tax_borne,
            gross_up: profile.gross_up,
            foreign_national: profile.foreign_national,
            tax_residency: profile.residency.as_str().to_owned(),
            domestic_from: profile.domestic_from,
            domestic_until: profile.domestic_until,
            updated_by_sub: by_sub.to_owned(),
        })
        .await?;
        if written == 0 {
            create!(ProfileRow {
                tenant_id: scope.id(),
                employee_id: profile.employee_id,
                tax_borne: profile.tax_borne,
                gross_up: profile.gross_up,
                foreign_national: profile.foreign_national,
                tax_residency: profile.residency.as_str().to_owned(),
                domestic_from: profile.domestic_from,
                domestic_until: profile.domestic_until,
                updated_by_sub: by_sub.to_owned(),
            })
            .await?;
        }
        ExclusionRow::query()
            .filter(ExclusionRow::tenant_id.eq(scope.id()) & ExclusionRow::employee_id.eq(profile.employee_id))
            .delete()
            .await?;
        for (kind, reason) in exclusions {
            create!(ExclusionRow {
                tenant_id: scope.id(),
                employee_id: profile.employee_id,
                kind: *kind,
                reason: reason.clone(),
                recorded_by_sub: by_sub.to_owned(),
            })
            .await?;
        }

        Ok(())
    }

    async fn events(&self, scope: TenantScope) -> laravel::Result<Vec<ThrEvent>> {
        let rows = EventRow::query()
            .filter(EventRow::tenant_id.eq(scope.id()))
            .order_by(EventRow::holiday_on.desc())
            .order_by(EventRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(ThrEvent::from).collect())
    }

    async fn events_in(&self, scope: TenantScope, period: &str) -> laravel::Result<Vec<ThrEvent>> {
        let rows = EventRow::query()
            .filter(EventRow::tenant_id.eq(scope.id()) & EventRow::period.eq(period))
            .order_by(EventRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(ThrEvent::from).collect())
    }

    async fn add_event(&self, scope: TenantScope, event: &ThrEvent) -> laravel::Result<ThrEvent> {
        let row = create!(EventRow {
            tenant_id: scope.id(),
            name: event.name.clone(),
            holiday_on: event.holiday_on,
            period: event.period.clone(),
            created_by_sub: event.created_by_sub.clone(),
        })
        .await?;

        Ok(row.into())
    }

    async fn remove_event(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let removed = EventRow::query()
            .filter(EventRow::tenant_id.eq(scope.id()) & EventRow::id.eq(id))
            .delete()
            .await?;

        Ok(removed > 0)
    }
}
