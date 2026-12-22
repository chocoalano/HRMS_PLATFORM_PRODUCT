//! Requests in the bell of those who answer them.

use std::collections::{HashMap, HashSet};

use crate::domains::approvals::application::ports::Bell;
use crate::domains::approvals::domain::Subject;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::{Tenant, TenantScope};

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

    async fn shut_out(&self, scope: TenantScope, user_ids: Vec<u64>) -> laravel::Result<HashSet<u64>> {
        access::shut_out(scope, user_ids).await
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
        employee_id: u64,
        except: &[u64],
        key: &str,
        title: &str,
    ) -> laravel::Result<()> {
        let permission = match subject {
            Subject::Leave => permission::LEAVE_MANAGE,
            Subject::Overtime => permission::OVERTIME_MANAGE,
            Subject::Reimbursement => permission::REIMBURSEMENT_MANAGE,
            Subject::CashAdvance => permission::CASH_ADVANCE_MANAGE,
            Subject::Requisition | Subject::Offer => permission::ATS_MANAGE,
        };
        let notice = notice(key, title, INBOX);

        let aside = |one: &User| except.contains(&one.id);

        notifications::deliver_to_deciders(tenant, permission, employee_id, aside, &[], &notice).await
    }

    async fn tell_finance(
        &self,
        tenant: &Tenant,
        subject: Subject,
        employee_id: u64,
        except: &[u64],
        key: &str,
        title: &str,
    ) -> laravel::Result<()> {
        let keepers = access::holders(tenant, permission::PAYROLL_MANAGE).await?;
        if keepers.iter().any(|one| !except.contains(&one.id)) {
            let notice = notice(key, title, INBOX);

            return notifications::deliver_to_holders(tenant, permission::PAYROLL_MANAGE, except, &notice).await;
        }

        self.tell_hr(tenant, subject, employee_id, except, key, title).await
    }

    async fn forget(&self, tenant: &Tenant, prefix: &str) -> laravel::Result<()> {
        notifications::forget(tenant, prefix).await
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
