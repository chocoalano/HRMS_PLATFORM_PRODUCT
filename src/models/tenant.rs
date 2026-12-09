use laravel::db::Builder;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::User;

/// A platform tenant, created locally the first time someone reaches HRMS through it.
#[model]
pub struct Tenant {
    pub id: u64,
    /// The identifier the SSO platform knows this tenant by. It never changes.
    pub sso_tenant_id: String,
    pub slug: Option<String>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Someone who has signed in to a tenant. It feeds the permission screen and decides nothing about access.
#[model]
pub struct TenantUser {
    pub id: u64,
    pub tenant_id: u64,
    pub user_id: u64,
    #[default]
    pub last_seen_at: Timestamp,
    /// Set while the platform no longer lists the tenant for the person; they stay on record.
    pub revoked_at: Option<Timestamp>,

    #[belongs_to]
    pub tenant: BelongsTo<Tenant>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl TenantUser {
    /// The ids of the people the platform lets into the tenant, as a subquery.
    pub fn members(tenant_id: u64) -> Builder {
        TenantUser::query()
            .filter(TenantUser::tenant_id.eq(tenant_id) & TenantUser::revoked_at.is_null())
            .select_column(TenantUser::user_id)
    }
}
