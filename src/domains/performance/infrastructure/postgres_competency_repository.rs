//! The competency library in PostgreSQL.

use laravel::db::Json;
use laravel::model::{create, update};

use super::records::PerformanceCompetency as Row;
use crate::domains::performance::domain::repositories::CompetencyRepository;
use crate::domains::performance::domain::{Competency, CompetencyDetails};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCompetencyRepository;

impl CompetencyRepository for PostgresCompetencyRepository {
    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<Competency>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::name.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;
        let mut all: Vec<Competency> = rows.into_iter().map(Competency::from).collect();
        all.sort_by_key(|one| one.archived);

        Ok(all)
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Competency>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Competency::from))
    }

    async fn add(&self, scope: TenantScope, details: &CompetencyDetails, created_by_sub: &str) -> laravel::Result<u64> {
        let row = create!(Row {
            tenant_id: scope.id(),
            name: details.name.clone(),
            description: details.description.clone(),
            levels: Json(details.levels.clone()),
            created_by_sub: created_by_sub.to_owned(),
        })
        .await?;

        Ok(row.id)
    }

    async fn update(&self, scope: TenantScope, id: u64, details: &CompetencyDetails) -> laravel::Result<()> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(held) {
            name: details.name.clone(),
            description: details.description.clone(),
            levels: Json(details.levels.clone()),
        })
        .await?;

        Ok(())
    }

    async fn archive(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(held) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }
}
