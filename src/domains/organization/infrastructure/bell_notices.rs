//! What waits for a decision, in the bell of those who may take it.

use crate::domains::organization::application::ports::Notices;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::notifications::deadlines::Again;
use crate::shared::notifications::{self, Aside, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellNotices;

impl Notices for BellNotices {
    async fn waiting(
        &self,
        tenant: &Tenant,
        employee_id: u64,
        key: &str,
        title: &str,
        aside: Aside<'_>,
    ) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some("/employment-approvals"),
        };
        let deciding = permission::EMPLOYEES_UPDATE;

        let about: Vec<u64> = aside.account.into_iter().collect();

        notifications::deliver_to_deciders(tenant, deciding, employee_id, |one| aside.holds(one), &about, &notice).await
    }

    async fn answered(&self, tenant: &Tenant, to_sub: &str, key: &str, title: &str) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some("/employment-approvals#decided"),
        };

        notifications::deliver(tenant, to_sub, &notice).await
    }

    async fn due(&self, tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<Option<Again>> {
        notifications::deadlines::due(tenant, queue, key).await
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
