//! What a tenant saved as reports, in PostgreSQL. A definition is a row that is renamed, shared and
//! put away; a version is a row that is written once and never updated.

use std::collections::HashMap;

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::mappers;
use super::records::{AnalyticsReportDefinition as Definition, AnalyticsReportVersion as Version};
use crate::domains::analytics::domain::report::{NewReport, Report, ReportSpec, Visibility};
use crate::domains::analytics::domain::repositories::ReportRepository;
use crate::shared::tenancy::TenantScope;

pub struct PostgresReportRepository;

/// The reports of these definitions, each at the version asked for, or at its latest.
async fn assemble(scope: TenantScope, definitions: Vec<Definition>, only: Option<u32>) -> laravel::Result<Vec<Report>> {
    if definitions.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = definitions.iter().map(|row| row.id).collect();
    let mut wanted = Version::tenant_id.eq(scope.id()) & Version::definition_id.is_in(ids);
    if let Some(version) = only {
        wanted &= Version::version.eq(i32::try_from(version).unwrap_or(i32::MAX));
    }
    let rows = Version::query()
        .filter(wanted)
        .order_by(Version::version.asc())
        .get()
        .await?;

    // Ascending, so the last of each definition is its latest.
    let mut latest: HashMap<u64, Version> = HashMap::new();
    for row in rows {
        latest.insert(row.definition_id, row);
    }

    Ok(definitions
        .into_iter()
        .filter_map(|row| {
            let version = latest.remove(&row.id)?;
            Some(Report {
                definition: mappers::definition(row)?,
                version: mappers::version(version),
            })
        })
        .collect())
}

async fn definition_by(scope: TenantScope, public_id: &str) -> laravel::Result<Option<Definition>> {
    Definition::query()
        .filter(Definition::tenant_id.eq(scope.id()) & Definition::public_id.eq(public_id.to_owned()))
        .first()
        .await
}

async fn written(
    scope: TenantScope,
    definition_id: u64,
    spec: &ReportSpec,
    sub: &str,
    number: i32,
) -> laravel::Result<()> {
    create!(Version {
        tenant_id: scope.id(),
        definition_id: definition_id,
        version: number,
        dataset: spec.dataset.clone(),
        fields: Json(spec.fields.clone()),
        filters: Json(spec.filters.clone()),
        group_by: Json(spec.group_by.clone()),
        aggregates: Json(spec.aggregates.clone()),
        order_by: Json(spec.order_by.clone()),
        retain_days: spec.retain_days.map(i32::from),
        created_by_sub: sub.to_owned(),
    })
    .await?;

    Ok(())
}

impl ReportRepository for PostgresReportRepository {
    async fn lock(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = format!("analytics_reports:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn visible_to(&self, scope: TenantScope, sub: &str, archived: bool) -> laravel::Result<Vec<Report>> {
        let mut wanted = Definition::tenant_id.eq(scope.id())
            & (Definition::visibility.eq(Visibility::Shared.as_str().to_owned())
                | Definition::owner_sub.eq(sub.to_owned()));
        if !archived {
            wanted &= Definition::archived_at.is_null();
        }
        let rows = Definition::query()
            .filter(wanted)
            .order_by(Definition::id.desc())
            .get()
            .await?;

        assemble(scope, rows, None).await
    }

    async fn find(&self, scope: TenantScope, public_id: &str) -> laravel::Result<Option<Report>> {
        let row = definition_by(scope, public_id).await?;

        Ok(assemble(scope, row.into_iter().collect(), None).await?.pop())
    }

    async fn find_version(&self, scope: TenantScope, public_id: &str, version: u32) -> laravel::Result<Option<Report>> {
        let row = definition_by(scope, public_id).await?;

        Ok(assemble(scope, row.into_iter().collect(), Some(version)).await?.pop())
    }

    async fn find_by_definition(
        &self,
        scope: TenantScope,
        definition_id: u64,
        version: u32,
    ) -> laravel::Result<Option<Report>> {
        let row = Definition::query()
            .filter(Definition::tenant_id.eq(scope.id()) & Definition::id.eq(definition_id))
            .first()
            .await?;

        Ok(assemble(scope, row.into_iter().collect(), Some(version)).await?.pop())
    }

    async fn create(&self, scope: TenantScope, new: NewReport) -> laravel::Result<Report> {
        let row = create!(Definition {
            tenant_id: scope.id(),
            public_id: laravel::str::uuid().to_string(),
            name: new.name.clone(),
            owner_sub: new.owner_sub.clone(),
            visibility: Visibility::Private.as_str().to_owned(),
        })
        .await?;
        written(scope, row.id, &new.spec, &new.owner_sub, 1).await?;

        self.find(scope, &row.public_id)
            .await?
            .ok_or_else(|| laravel::Error::msg("the report that was just written is not there"))
    }

    async fn add_version(
        &self,
        scope: TenantScope,
        definition_id: u64,
        spec: &ReportSpec,
        created_by_sub: &str,
    ) -> laravel::Result<Report> {
        let last = Version::query()
            .filter(Version::tenant_id.eq(scope.id()) & Version::definition_id.eq(definition_id))
            .order_by(Version::version.desc())
            .first()
            .await?;
        written(
            scope,
            definition_id,
            spec,
            created_by_sub,
            last.map_or(1, |row| row.version + 1),
        )
        .await?;

        let row = Definition::query()
            .filter(Definition::tenant_id.eq(scope.id()) & Definition::id.eq(definition_id))
            .first()
            .await?;

        assemble(scope, row.into_iter().collect(), None)
            .await?
            .pop()
            .ok_or_else(|| laravel::Error::msg("the report that was just written is not there"))
    }

    async fn rename(&self, scope: TenantScope, definition_id: u64, name: &str) -> laravel::Result<()> {
        update!(Definition::query().filter(Definition::tenant_id.eq(scope.id()) & Definition::id.eq(definition_id)) {
            name: name.to_owned(),
        })
        .await?;

        Ok(())
    }

    async fn set_visibility(
        &self,
        scope: TenantScope,
        definition_id: u64,
        visibility: Visibility,
    ) -> laravel::Result<()> {
        update!(Definition::query().filter(Definition::tenant_id.eq(scope.id()) & Definition::id.eq(definition_id)) {
            visibility: visibility.as_str().to_owned(),
        })
        .await?;

        Ok(())
    }

    async fn archive(&self, scope: TenantScope, definition_id: u64) -> laravel::Result<()> {
        let now: Timestamp = laravel::now().into();
        update!(Definition::query().filter(Definition::tenant_id.eq(scope.id()) & Definition::id.eq(definition_id)) {
            archived_at: Some(now),
        })
        .await?;

        Ok(())
    }
}
