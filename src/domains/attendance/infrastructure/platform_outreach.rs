//! The tenants of the platform, their accounts, and the bell.

use crate::domains::attendance::application::ports::Outreach;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct PlatformOutreach;

impl Outreach for PlatformOutreach {
    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        Tenant::query().order_by(Tenant::id.asc()).get().await
    }

    async fn sub_of(&self, user_id: u64) -> laravel::Result<Option<String>> {
        Ok(User::find(user_id).await?.map(|user| user.sub))
    }

    async fn notify(&self, tenant: &Tenant, sub: &str, key: &str, title: &str, link: &str) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some(link),
        };

        notifications::deliver(tenant, sub, &notice).await
    }

    async fn settled(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }

    async fn chase(&self, tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<()> {
        notifications::deadlines::chase(tenant, queue, key).await
    }

    async fn approvers(&self, tenant: &Tenant) -> laravel::Result<Vec<String>> {
        let holders = access::holders(tenant, permission::ATTENDANCE_APPROVE).await?;

        Ok(holders.into_iter().map(|user| user.sub).collect())
    }
}
