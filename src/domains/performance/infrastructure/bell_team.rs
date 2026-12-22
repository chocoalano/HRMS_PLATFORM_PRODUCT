//! People's bells.

use crate::domains::performance::application::ports::Team;
use crate::shared::auth::User;
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellTeam;

impl Team for BellTeam {
    async fn notify(
        &self,
        tenant: &Tenant,
        user_id: u64,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> laravel::Result<()> {
        let Some(account) = User::find(user_id).await? else {
            return Ok(());
        };

        notifications::deliver(tenant, &account.sub, &Notice { key, title, link }).await
    }

    async fn account_sub(&self, user_id: u64) -> laravel::Result<Option<String>> {
        Ok(User::find(user_id).await?.map(|account| account.sub))
    }

    async fn settle(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }

    async fn settle_under(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle_under(tenant, key).await
    }
}
