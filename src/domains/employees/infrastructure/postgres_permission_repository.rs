//! Permissions in PostgreSQL: the accounts are central, what they hold is in the tenant's database.

use laravel::db::{self, Builder};
use laravel::pagination::Paginator;

use crate::domains::employees::domain::repositories::PermissionRepository;
use crate::domains::employees::domain::{Account, Member};
use crate::shared::auth::User;
use crate::shared::auth::access;
use crate::shared::tenancy::branch_access::Seen;
use crate::shared::tenancy::{Tenant, TenantUser};

pub struct PostgresPermissionRepository;

impl PermissionRepository for PostgresPermissionRepository {
    async fn members(&self, tenant: &Tenant, page: Option<u64>, per_page: u64) -> laravel::Result<Paginator<Member>> {
        let found = members(tenant)
            .order_by(User::name.asc())
            .order_by(User::id.asc())
            .paginate(per_page)
            .page(page)
            .await?;
        let mut held = Vec::new();
        for user in found.items() {
            held.push(member_of(user, tenant).await?);
        }
        let mut held = held.into_iter();

        Ok(found.map(|_| held.next().expect("one for each person on the page")))
    }

    async fn member(&self, tenant: &Tenant, id: u64) -> laravel::Result<Option<Member>> {
        match members(tenant).filter(User::id.eq(id)).first().await? {
            Some(user) => Ok(Some(member_of(&user, tenant).await?)),
            None => Ok(None),
        }
    }

    async fn holding(&self, tenant: &Tenant, permission: &str) -> laravel::Result<Vec<Account>> {
        let holders = access::holders(tenant, permission).await?;

        Ok(holders.into_iter().map(Account::from).collect())
    }

    async fn holding_anywhere(&self, tenant: &Tenant, permission: &str) -> laravel::Result<Vec<(Account, Seen)>> {
        let holders = access::holders_anywhere(tenant, permission).await?;

        Ok(holders
            .into_iter()
            .map(|holder| (Account::from(holder.user), holder.sees))
            .collect())
    }

    async fn prepare(&self, tenant: &Tenant) -> laravel::Result<()> {
        access::ensure_tenant(tenant).await
    }

    async fn take_turn(&self, id: u64) -> laravel::Result<()> {
        // The person's row is central, so the turn is taken in the tenant's database instead.
        let turn = id as i64;
        db::query!("SELECT pg_advisory_xact_lock({turn})").statement().await?;

        Ok(())
    }

    async fn replace(&self, tenant: &Tenant, id: u64, roles: &[String], permissions: &[String]) -> laravel::Result<()> {
        let user = members(tenant).filter(User::id.eq(id)).first_or_fail().await?;
        access::replace_access(&user, tenant, roles, permissions).await
    }
}

/// The people the platform lets into the tenant: not left, not deleted.
fn members(tenant: &Tenant) -> Builder<User> {
    User::query().filter(User::deleted_at.is_null() & User::id.is_in(TenantUser::members(tenant.id)))
}

async fn member_of(user: &User, tenant: &Tenant) -> laravel::Result<Member> {
    Ok(Member {
        account: Account {
            id: user.id,
            sub: user.sub.clone(),
            name: user.name.clone(),
            email: user.email.clone(),
        },
        roles: access::roles(user, tenant).await?,
        permissions: access::direct_permissions(user, tenant).await?,
    })
}
