use std::collections::HashSet;

use laravel::db::{self, Builder};

use crate::domains::employees::domain::Account;
use crate::domains::employees::domain::repositories::AccountDirectory;
use crate::shared::auth::User;
use crate::shared::auth::access;
use crate::shared::tenancy::{Tenant, TenantScope, TenantUser};

pub struct PostgresAccountDirectory;

fn members(scope: TenantScope) -> Builder<User> {
    User::query().filter(User::deleted_at.is_null() & User::id.is_in(TenantUser::members(scope.id())))
}

fn accounts(users: Vec<User>) -> Vec<Account> {
    users.into_iter().map(Account::from).collect()
}

impl AccountDirectory for PostgresAccountDirectory {
    async fn find(&self, user_id: u64) -> laravel::Result<Option<Account>> {
        let user = User::query()
            .filter(User::id.eq(user_id) & User::deleted_at.is_null())
            .first()
            .await?;

        Ok(user.map(Account::from))
    }

    async fn by_sub(&self, sub: &str) -> laravel::Result<Option<Account>> {
        Ok(User::first_where(User::sub.eq(sub)).await?.map(Account::from))
    }

    async fn verified_with_email(&self, email: &str) -> laravel::Result<Vec<Account>> {
        let users = User::query()
            .filter(User::deleted_at.is_null() & User::email_verified.eq(true) & db::raw!("lower(email) = {email}"))
            .get()
            .await?;

        Ok(accounts(users))
    }

    async fn may_be_told(&self, scope: TenantScope, user_id: u64) -> laravel::Result<bool> {
        let shut_out = access::shut_out(scope, vec![user_id]).await?;

        Ok(!shut_out.contains(&user_id) && self.is_member(scope, user_id).await?)
    }

    async fn is_member(&self, scope: TenantScope, user_id: u64) -> laravel::Result<bool> {
        TenantUser::query()
            .filter(
                TenantUser::tenant_id.eq(scope.id())
                    & TenantUser::user_id.eq(user_id)
                    & TenantUser::revoked_at.is_null(),
            )
            .exists()
            .await
    }

    async fn member_emails(&self, scope: TenantScope) -> laravel::Result<HashSet<String>> {
        let emails = members(scope)
            .filter(User::email_verified.eq(true))
            .pluck(User::email)
            .await?;

        Ok(emails.into_iter().map(|email| email.trim().to_lowercase()).collect())
    }

    async fn members_except(&self, scope: TenantScope, taken: Vec<u64>, limit: u64) -> laravel::Result<Vec<Account>> {
        let users = members(scope)
            .filter(User::id.is_not_in(taken))
            .order_by(User::name.asc())
            .order_by(User::id.asc())
            .limit(limit)
            .get()
            .await?;

        Ok(accounts(users))
    }

    async fn member_except(
        &self,
        scope: TenantScope,
        taken: Vec<u64>,
        user_id: u64,
    ) -> laravel::Result<Option<Account>> {
        let user = members(scope)
            .filter(User::id.is_not_in(taken))
            .filter(User::id.eq(user_id))
            .first()
            .await?;

        Ok(user.map(Account::from))
    }

    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        Tenant::query().order_by(Tenant::id.asc()).get().await
    }

    async fn tenant(&self, id: u64) -> laravel::Result<Tenant> {
        Tenant::find_or_fail(id).await
    }

    async fn tenant_by_public_id(&self, public_id: &str) -> laravel::Result<Tenant> {
        Tenant::query()
            .filter(Tenant::sso_tenant_id.eq(public_id))
            .first_or_fail()
            .await
    }
}
