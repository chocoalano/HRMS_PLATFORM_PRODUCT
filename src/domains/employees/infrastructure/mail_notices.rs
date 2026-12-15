//! The notices sent by email. They wait on the queue, which tries again when the provider fails.

use laravel::mail::{self, Address, Mailable};

use crate::domains::employees::application::ports::Notices;
use crate::domains::employees::domain::{Account, ReminderLine};
use crate::shared::auth::access::{self, permission};
use crate::shared::notifications::{self, Notice};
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
    async fn reminder_digest(&self, tenant: &str, to: &Account, lines: &[ReminderLine]) -> laravel::Result<()> {
        let digest = ReminderDigest {
            tenant: tenant.to_owned(),
            name: to.name.clone(),
            lines: lines.to_vec(),
        };

        mail::to(Address::new(&to.email).with_name(&to.name))
            .queue(digest)
            .await?;

        Ok(())
    }

    async fn in_app(&self, tenant: &Tenant, to_sub: &str, key: &str, title: &str, link: &str) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some(link),
        };

        notifications::deliver(tenant, to_sub, &notice).await
    }

    async fn chase(&self, tenant: &Tenant, queue: &str, key: &str) -> laravel::Result<()> {
        notifications::deadlines::chase(tenant, queue, key).await
    }

    async fn waiting(&self, tenant: &Tenant, key: &str, title: &str, except: &[u64]) -> laravel::Result<()> {
        let notice = Notice {
            key,
            title,
            link: Some("/employment-approvals"),
        };

        notifications::deliver_to_holders(tenant, permission::EMPLOYEES_UPDATE, except, &notice).await
    }

    async fn profile_waiting(&self, tenant: &Tenant, key: &str, title: &str, except: &[u64]) -> laravel::Result<()> {
        let holders = access::holders(tenant, permission::EMPLOYEES_SENSITIVE).await?;
        if holders.iter().any(|one| !except.contains(&one.id)) {
            let notice = Notice {
                key,
                title,
                link: Some("/profile-changes"),
            };

            return notifications::deliver_to_holders(tenant, permission::EMPLOYEES_SENSITIVE, except, &notice).await;
        }
        let stuck = format!("Belum ada yang bisa memutuskan, beri izin kepada orang lain. {title}");
        let notice = Notice {
            key,
            title: &stuck,
            link: Some("/employees"),
        };

        notifications::deliver_to_holders(tenant, permission::PERMISSIONS_MANAGE, &[], &notice).await
    }

    async fn settled(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }
}
