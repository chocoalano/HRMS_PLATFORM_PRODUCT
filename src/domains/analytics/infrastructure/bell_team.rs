//! People's bells.

use crate::domains::analytics::application::ports::Team;
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellTeam;

impl Team for BellTeam {
    async fn notify(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> laravel::Result<()> {
        notifications::deliver(tenant, sub, &Notice { key, title, link }).await
    }

    async fn stuck(&self, tenant: &Tenant, key: &str, title: &str) -> laravel::Result<()> {
        notifications::deliver_stuck(tenant, &[], &Notice { key, title, link: None }).await
    }

    async fn settle(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }
}
