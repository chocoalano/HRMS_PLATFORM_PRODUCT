//! The company's time zone in PostgreSQL.

use crate::domains::organization::TimeZoneRepository;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::zone::{self, TenantZone};

pub struct PostgresTimeZoneRepository;

impl TimeZoneRepository for PostgresTimeZoneRepository {
    async fn current(&self, scope: TenantScope) -> laravel::Result<TenantZone> {
        zone::current(scope).await
    }

    async fn save(&self, scope: TenantScope, zone: &TenantZone) -> laravel::Result<()> {
        zone::save(scope, zone).await
    }
}
