//! What is said about a withdrawal, in the bell of whoever it concerns.

use crate::domains::earned_wage::application::ports::Bell;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellNotices;

/// Where those who keep the books look at what failed or is not known.
const QUEUE: &str = "/earned-wage/exceptions";

impl Bell for BellNotices {
    async fn tell_finance(&self, tenant: &Tenant, except: &[&str], key: &str, title: &str) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some(QUEUE),
        };
        for holder in access::holders(tenant, permission::EARNED_WAGE_MANAGE).await? {
            if !except.contains(&holder.sub.as_str()) {
                notifications::deliver(tenant, &holder.sub, &notice).await?;
            }
        }

        Ok(())
    }

    async fn tell_employee(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
        withdrawal_id: u64,
    ) -> laravel::Result<()> {
        let link = format!("/earned-wage/withdrawals/{withdrawal_id}");
        let notice = Notice {
            key,
            title,
            link: Some(&link),
        };

        notifications::deliver(tenant, sub, &notice).await
    }

    async fn settled(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }
}
