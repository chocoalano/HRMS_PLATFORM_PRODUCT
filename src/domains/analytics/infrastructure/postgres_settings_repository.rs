//! The analytics settings of a tenant, in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};

use super::records::AnalyticsSetting as Row;
use crate::domains::analytics::domain::Settings;
use crate::domains::analytics::domain::anomaly::Thresholds;
use crate::domains::analytics::domain::repositories::SettingsRepository;
use crate::shared::tenancy::TenantScope;

pub struct PostgresSettingsRepository;

impl SettingsRepository for PostgresSettingsRepository {
    async fn get(&self, scope: TenantScope) -> laravel::Result<Settings> {
        let row = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;

        Ok(row.map(Settings::from).unwrap_or_default())
    }

    async fn save(&self, scope: TenantScope, settings: &Settings) -> laravel::Result<()> {
        // Two first saves at once would both find no row; the second waits and updates the first's.
        let key = format!("analytics_settings:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;
        let written = update!(Row::query().filter(Row::tenant_id.eq(scope.id())) {
            privacy_threshold: i32::from(settings.privacy_threshold),
            output_retention_days: i32::from(settings.output_retention_days),
            confidential_needs_approval: settings.confidential_needs_approval,
        })
        .await?;
        if written == 0 {
            create!(Row {
                tenant_id: scope.id(),
                privacy_threshold: i32::from(settings.privacy_threshold),
                output_retention_days: i32::from(settings.output_retention_days),
                confidential_needs_approval: settings.confidential_needs_approval,
            })
            .await?;
        }

        Ok(())
    }

    async fn thresholds(&self, scope: TenantScope) -> laravel::Result<Thresholds> {
        let row = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;
        let kept = Thresholds::default();
        let number =
            |value: Option<i32>, otherwise: u32| value.and_then(|value| u32::try_from(value).ok()).unwrap_or(otherwise);

        Ok(row
            .map_or(kept, |row| Thresholds {
                burst_accesses: number(row.anomaly_burst_accesses, kept.burst_accesses),
                distinct_employees: number(row.anomaly_distinct_employees, kept.distinct_employees),
                refusals: number(row.anomaly_refusals, kept.refusals),
            })
            .clamped())
    }

    async fn save_thresholds(&self, scope: TenantScope, thresholds: &Thresholds) -> laravel::Result<()> {
        let number = |value: u32| Some(i32::try_from(value).unwrap_or(i32::MAX));
        // The same turn as the settings themselves: two first saves would both find no row.
        let key = format!("analytics_settings:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;
        let written = update!(Row::query().filter(Row::tenant_id.eq(scope.id())) {
            anomaly_burst_accesses: number(thresholds.burst_accesses),
            anomaly_distinct_employees: number(thresholds.distinct_employees),
            anomaly_refusals: number(thresholds.refusals),
        })
        .await?;
        if written == 0 {
            let kept = Settings::default();
            create!(Row {
                tenant_id: scope.id(),
                privacy_threshold: i32::from(kept.privacy_threshold),
                output_retention_days: i32::from(kept.output_retention_days),
                confidential_needs_approval: kept.confidential_needs_approval,
                anomaly_burst_accesses: number(thresholds.burst_accesses),
                anomaly_distinct_employees: number(thresholds.distinct_employees),
                anomaly_refusals: number(thresholds.refusals),
            })
            .await?;
        }

        Ok(())
    }
}
