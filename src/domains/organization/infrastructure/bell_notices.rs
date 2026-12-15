//! What waits for a decision, in the bell of those who may take it.

use crate::domains::organization::application::ports::Notices;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellNotices;

impl Notices for BellNotices {
    async fn waiting(&self, tenant: &Tenant, key: &str, title: &str, except: &[u64]) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some("/employment-approvals"),
        };

        notifications::deliver_to_holders(tenant, permission::EMPLOYEES_UPDATE, except, &notice).await
    }

    async fn chase(&self, tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<()> {
        notifications::deadlines::chase(tenant, queue, key).await
    }

    async fn settled(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }

    async fn announce(&self, tenant: &Tenant, accounts: &[u64], key: &str, title: &str) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some("/announcements"),
        };
        let people = User::query().filter(User::id.is_in(accounts.to_vec())).get().await?;
        for person in people {
            notifications::deliver(tenant, &person.sub, &notice).await?;
        }

        Ok(())
    }

    async fn seen(&self, tenant: &Tenant, user_id: u64, key: &str) -> laravel::Result<()> {
        match User::find(user_id).await? {
            Some(person) => notifications::seen(tenant, &person.sub, key).await,
            None => Ok(()),
        }
    }
}
