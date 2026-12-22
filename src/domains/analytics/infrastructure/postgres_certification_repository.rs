//! What a tenant decided about its metrics, in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};

use super::mappers::certification;
use super::records::AnalyticsMetricCertification as Row;
use crate::domains::analytics::domain::repositories::CertificationRepository;
use crate::domains::analytics::domain::{Certification, MetricKey};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCertificationRepository;

impl CertificationRepository for PostgresCertificationRepository {
    async fn lock(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = format!("analytics_catalog:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<Certification>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().filter_map(certification).collect())
    }

    async fn find(&self, scope: TenantScope, key: MetricKey) -> laravel::Result<Option<Certification>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::metric_key.eq(key.as_str()))
            .first()
            .await?;

        Ok(row.and_then(certification))
    }

    async fn save(&self, scope: TenantScope, row: &Certification) -> laravel::Result<()> {
        let version = i32::try_from(row.version).unwrap_or(i32::MAX);
        let written =
            update!(Row::query().filter(Row::tenant_id.eq(scope.id()) & Row::metric_key.eq(row.key.as_str())) {
                version: version,
                state: row.state.as_str().to_owned(),
                owner_sub: row.owner_sub.clone(),
                certified_by_sub: row.certified_by_sub.clone(),
                certified_at: row.certified_at,
                validation_note: row.validation_note.clone(),
            })
            .await?;
        if written == 0 {
            create!(Row {
                tenant_id: scope.id(),
                metric_key: row.key.as_str().to_owned(),
                version: version,
                state: row.state.as_str().to_owned(),
                owner_sub: row.owner_sub.clone(),
                certified_by_sub: row.certified_by_sub.clone(),
                certified_at: row.certified_at,
                validation_note: row.validation_note.clone(),
            })
            .await?;
        }

        Ok(())
    }
}
