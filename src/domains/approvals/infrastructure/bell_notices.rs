//! Requests in the bell of those who answer them.

use std::collections::HashMap;

use crate::domains::approvals::application::ports::Bell;
use crate::domains::approvals::domain::Subject;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellNotices;

const INBOX: &str = "/approvals";

impl Bell for BellNotices {
    async fn tell(&self, tenant: &Tenant, user_id: u64, key: &str, title: &str) -> laravel::Result<()> {
        let Some(user) = User::find(user_id).await? else {
            return Ok(());
        };

        notifications::deliver(tenant, &user.sub, &notice(key, title, INBOX)).await
    }

    async fn tell_asker(&self, tenant: &Tenant, sub: &str, key: &str, title: &str) -> laravel::Result<()> {
        notifications::deliver(tenant, sub, &notice(key, title, "/dashboard")).await
    }

    async fn suspended(&self, user_ids: Vec<u64>) -> laravel::Result<Vec<u64>> {
        if user_ids.is_empty() {
            return Ok(Vec::new());
        }
        let found = User::query()
            .filter(User::id.is_in(user_ids) & User::suspended.eq(true))
            .get()
            .await?;

        Ok(found.into_iter().map(|user| user.id).collect())
    }

    async fn accounts(&self, subs: Vec<String>) -> laravel::Result<HashMap<String, (u64, String)>> {
        if subs.is_empty() {
            return Ok(HashMap::new());
        }
        let found = User::query().filter(User::sub.is_in(subs)).get().await?;

        Ok(found.into_iter().map(|user| (user.sub, (user.id, user.name))).collect())
    }

    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        Tenant::query().order_by(Tenant::id.asc()).get().await
    }

    async fn tell_hr(
        &self,
        tenant: &Tenant,
        subject: Subject,
        except: &[u64],
        key: &str,
        title: &str,
    ) -> laravel::Result<()> {
        let permission = match subject {
            Subject::Leave => permission::LEAVE_MANAGE,
            Subject::Overtime => permission::OVERTIME_MANAGE,
        };

        let keepers = access::holders(tenant, permission).await?;
        if keepers.iter().any(|one| !except.contains(&one.id)) {
            return notifications::deliver_to_holders(tenant, permission, except, &notice(key, title, INBOX)).await;
        }
        let stuck = format!("Belum ada yang bisa memutuskan, beri izin kepada orang lain. {title}");
        let notice = notice(key, &stuck, "/employees");

        notifications::deliver_to_holders(tenant, permission::PERMISSIONS_MANAGE, &[], &notice).await
    }

    async fn tell_finance(
        &self,
        tenant: &Tenant,
        subject: Subject,
        except: &[u64],
        key: &str,
        title: &str,
    ) -> laravel::Result<()> {
        let keepers = access::holders(tenant, permission::PAYROLL_MANAGE).await?;
        if keepers.iter().any(|one| !except.contains(&one.id)) {
            let notice = notice(key, title, INBOX);

            return notifications::deliver_to_holders(tenant, permission::PAYROLL_MANAGE, except, &notice).await;
        }

        self.tell_hr(tenant, subject, except, key, title).await
    }

    async fn settled(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }
}

fn notice<'a>(key: &'a str, title: &'a str, link: &'a str) -> Notice<'a> {
    Notice {
        key,
        title,
        link: Some(link),
    }
}
