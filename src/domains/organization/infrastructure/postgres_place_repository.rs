//! The platform's companies and branches, read from the tenant database's `core` schema.

use laravel::db;
use serde::Deserialize;

use crate::domains::organization::domain::Branch;
use crate::domains::organization::domain::repositories::PlaceRepository;

pub struct PostgresPlaceRepository;

#[derive(Deserialize)]
struct Row {
    id: u64,
    company: String,
    name: String,
}

impl PlaceRepository for PostgresPlaceRepository {
    async fn branches(&self) -> laravel::Result<Vec<Branch>> {
        // The role's search path is `hrms`, so these are named with their schema.
        let found: Option<String> = db::query!(
            "SELECT coalesce(
                 json_agg(json_build_object('id', b.id, 'company', c.name, 'name', b.name) ORDER BY c.name, b.name, b.id),
                 '[]')::text
             FROM core.branches AS b JOIN core.companies AS c ON c.id = b.company_id
             WHERE c.archived_at IS NULL"
        )
        .scalar()
        .await?;
        let rows: Vec<Row> = serde_json::from_str(found.as_deref().unwrap_or("[]"))?;

        Ok(rows
            .into_iter()
            .map(|row| Branch {
                id: row.id,
                company: row.company,
                name: row.name,
            })
            .collect())
    }
}
