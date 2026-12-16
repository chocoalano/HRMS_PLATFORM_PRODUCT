//! The notices sent by email. They wait on the queue, which tries again when the provider fails.

use laravel::mail::{self, Address, Mailable};

use crate::domains::employees::application::ports::Notices;
use crate::domains::employees::domain::{Account, ReminderLine};
use crate::shared::auth::access::permission;
use crate::shared::notifications::deadlines::Again;
use crate::shared::notifications::{self, Aside, Notice, settings};
use crate::shared::tenancy::Tenant;

/// What is coming in one tenant, for one person who may act on it.
#[derive(Clone, Mailable)]
#[mail(subject = "Pengingat HR di {tenant}", view = "mail.reminder-digest")]
pub struct ReminderDigest {
    pub tenant: String,
    pub name: String,
    pub lines: Vec<ReminderLine>,
}

pub struct MailNotices;

impl Notices for MailNotices {
    async fn reminder_digest(&self, tenant: &Tenant, to: &Account, lines: &[ReminderLine]) -> laravel::Result<()> {
        if !settings::wants_email(tenant, &to.sub).await? {
            return Ok(());
        }
        let digest = ReminderDigest {
            tenant: tenant.name.clone(),
            name: to.name.clone(),
            lines: lines.to_vec(),
        };

        mail::to(Address::new(&to.email).with_name(&to.name))
            .queue(digest)
            .await?;

        Ok(())
    }

    async fn in_app(
        &self,
        tenant: &Tenant,
        to_sub: &str,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> laravel::Result<()> {
        let notice = Notice { key, title, link };

        notifications::deliver(tenant, to_sub, &notice).await
    }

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

    async fn profile_waiting(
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
            link: Some("/profile-changes"),
        };
        let deciding = permission::EMPLOYEES_SENSITIVE;

        notifications::deliver_to_deciders(tenant, deciding, employee_id, |one| aside.holds(one), &[], &notice).await
    }

    async fn stuck(&self, tenant: &Tenant, key: &str, title: &str) -> laravel::Result<()> {
        notifications::deliver_stuck(tenant, &[], &Notice { key, title, link: None }).await
    }

    async fn due(&self, tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<Option<Again>> {
        notifications::deadlines::due(tenant, queue, key).await
    }

    async fn settled(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }
}
