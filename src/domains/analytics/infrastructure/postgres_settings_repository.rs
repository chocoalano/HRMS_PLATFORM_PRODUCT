//! The analytics settings of a tenant, in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};

use super::records::AnalyticsSetting as Row;
use crate::domains::analytics::domain::anomaly::Thresholds;
use crate::domains::analytics::domain::repositories::SettingsRepository;
use crate::domains::analytics::domain::{AccessWatch, Settings, WorkingHours};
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

    async fn watch(&self, scope: TenantScope) -> laravel::Result<AccessWatch> {
        let row = Row::query().filter(Row::tenant_id.eq(scope.id())).first().await?;
        let kept = AccessWatch::default();
        let Some(row) = row else { return Ok(kept) };
        let number =
            |value: Option<i32>, otherwise: u32| value.and_then(|value| u32::try_from(value).ok()).unwrap_or(otherwise);
        let thresholds = Thresholds {
            burst_accesses: number(row.anomaly_burst_accesses, kept.thresholds.burst_accesses),
            burst_minutes: number(row.anomaly_burst_minutes, kept.thresholds.burst_minutes),
            distinct_employees: number(row.anomaly_distinct_employees, kept.thresholds.distinct_employees),
            refusals: number(row.anomaly_refusals, kept.thresholds.refusals),
        }
        .clamped();
        // Half a pair, or a pair that is not in order, is not a working day: the code's stands.
        let hour = |value: Option<i32>| value.and_then(|value| u8::try_from(value).ok());
        let hours = match (hour(row.export_hours_from), hour(row.export_hours_until)) {
            (Some(from), Some(until)) => Some(WorkingHours {
                from,
                until,
                weekend_rest: kept.hours.weekend_rest,
            }),
            _ => None,
        }
        .filter(|hours| hours.check().is_ok())
        .unwrap_or(kept.hours);

        Ok(AccessWatch {
            thresholds,
            hours: WorkingHours {
                weekend_rest: row.export_weekend_rest.unwrap_or(kept.hours.weekend_rest),
                ..hours
            },
        })
    }

    async fn save_watch(&self, scope: TenantScope, watch: &AccessWatch) -> laravel::Result<()> {
        let number = |value: u32| Some(i32::try_from(value).unwrap_or(i32::MAX));
        let (thresholds, hours) = (&watch.thresholds, &watch.hours);
        // The same turn as the settings themselves: two first saves would both find no row.
        let key = format!("analytics_settings:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;
        let written = update!(Row::query().filter(Row::tenant_id.eq(scope.id())) {
            anomaly_burst_accesses: number(thresholds.burst_accesses),
            anomaly_burst_minutes: number(thresholds.burst_minutes),
            anomaly_distinct_employees: number(thresholds.distinct_employees),
            anomaly_refusals: number(thresholds.refusals),
            export_hours_from: Some(i32::from(hours.from)),
            export_hours_until: Some(i32::from(hours.until)),
            export_weekend_rest: Some(hours.weekend_rest),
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
                anomaly_burst_minutes: number(thresholds.burst_minutes),
                anomaly_distinct_employees: number(thresholds.distinct_employees),
                anomaly_refusals: number(thresholds.refusals),
                export_hours_from: Some(i32::from(hours.from)),
                export_hours_until: Some(i32::from(hours.until)),
                export_weekend_rest: Some(hours.weekend_rest),
            })
            .await?;
        }

        Ok(())
    }
}
