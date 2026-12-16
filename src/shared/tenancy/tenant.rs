use laravel::db::Builder;
use laravel::model::{BelongsTo, model, update};
use laravel::time::Timestamp;

use crate::shared::auth::User;

/// A platform tenant, created locally the first time someone reaches HRMS through it.
#[model(connection = "postgres")]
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
#[model(connection = "postgres")]
pub struct TenantUser {
    pub id: u64,
    pub tenant_id: u64,
    pub user_id: u64,
    #[default]
    pub last_seen_at: Timestamp,
    /// Set while the platform no longer lists the tenant for the person; they stay on record.
    pub revoked_at: Option<Timestamp>,
    /// Whether the platform last said they administer HRMS here, for notices written when they are
    /// not being served.
    #[default]
    pub is_admin: bool,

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

/// A tenant seen before the platform made its database has no HR data to unlink.
pub async fn has_database(tenant: &Tenant) -> laravel::Result<bool> {
    let database = super::TenantContext::of(&tenant.sso_tenant_id)?.database().to_owned();
    let found: Option<i64> = laravel::db::connection(super::CENTRAL)?
        .query("SELECT count(*) FROM pg_database WHERE datname = $1")
        .bind(database)
        .scalar()
        .await?;

    Ok(found.unwrap_or_default() > 0)
}

/// Marks the tenants the platform no longer lists for the person as revoked, and the ones it lists
/// as active. The rows stay: `tenant_users` is where the person has been. `admin_of` are those the
/// person administers.
pub async fn keep_memberships_in_step(user: &User, tenant_ids: &[u64], admin_of: &[u64]) -> laravel::Result<()> {
    let mine = TenantUser::user_id.eq(user.id);
    let listed = TenantUser::tenant_id.is_in(tenant_ids.to_vec());

    update!(TenantUser::query().filter(mine.clone() & listed.clone() & !TenantUser::revoked_at.is_null()) {
        revoked_at: None::<Timestamp>
    })
    .await?;
    update!(TenantUser::query().filter(mine.clone() & !listed & TenantUser::revoked_at.is_null()) {
        revoked_at: Some(laravel::now().timestamp())
    })
    .await?;
    let administered = TenantUser::tenant_id.is_in(admin_of.to_vec());
    update!(TenantUser::query().filter(mine.clone() & administered.clone()) {
        is_admin: true
    })
    .await?;
    update!(TenantUser::query().filter(mine & !administered) {
        is_admin: false
    })
    .await?;

    Ok(())
}
