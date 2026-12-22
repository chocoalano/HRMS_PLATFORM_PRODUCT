//! Who may score candidates and do onboarding work, and their bells.

use std::collections::HashSet;

use crate::domains::ats::application::ports::Team;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellTeam;

impl Team for BellTeam {
    async fn evaluators(&self, tenant: &Tenant) -> laravel::Result<HashSet<u64>> {
        // Scoring is of the candidates one is given, so being limited to branches does not take it away.
        Ok(access::holders_anywhere(tenant, permission::ATS_EVALUATE)
            .await?
            .into_iter()
            .map(|holder| holder.user.id)
            .collect())
    }

    async fn workers(&self, tenant: &Tenant) -> laravel::Result<HashSet<u64>> {
        let mut workers = HashSet::new();
        for right in [permission::ONBOARDING_WORK, permission::ATS_MANAGE] {
            workers.extend(
                access::holders_anywhere(tenant, right)
                    .await?
                    .into_iter()
                    .map(|holder| holder.user.id),
            );
        }

        Ok(workers)
    }

    async fn keepers(&self, tenant: &Tenant) -> laravel::Result<Vec<String>> {
        Ok(access::holders(tenant, permission::ATS_MANAGE)
            .await?
            .into_iter()
            .map(|user| user.sub)
            .collect())
    }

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

    async fn tell(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> laravel::Result<()> {
        notifications::deliver(tenant, sub, &Notice { key, title, link }).await
    }

    async fn settle(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }

    async fn settle_under(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle_under(tenant, key).await
    }

    async fn forget(&self, tenant: &Tenant, prefix: &str) -> laravel::Result<()> {
        notifications::forget(tenant, prefix).await
    }
}
