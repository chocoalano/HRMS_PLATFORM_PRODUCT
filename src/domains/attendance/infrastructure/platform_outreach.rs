//! The tenants of the platform, their accounts, and the bell.

use crate::domains::attendance::application::ports::Outreach;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::deadlines::Again;
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct PlatformOutreach;

impl Outreach for PlatformOutreach {
    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        Tenant::query().order_by(Tenant::id.asc()).get().await
    }

    async fn sub_of(&self, tenant: &Tenant, user_id: u64) -> laravel::Result<Option<String>> {
        let shut_out = access::shut_out(TenantScope::of(tenant), vec![user_id]).await?;
        if shut_out.contains(&user_id) {
            return Ok(None);
        }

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

    async fn due(&self, tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<Option<Again>> {
        notifications::deadlines::due(tenant, queue, key).await
    }

    async fn ask_approvers(
        &self,
        tenant: &Tenant,
        employee_id: u64,
        except: &[String],
        key: &str,
        title: &str,
    ) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some("/attendance/approvals"),
        };

        notifications::deliver_to_deciders(
            tenant,
            permission::ATTENDANCE_APPROVE,
            employee_id,
            |one| except.contains(&one.sub),
            &[],
            &notice,
        )
        .await
    }
}
