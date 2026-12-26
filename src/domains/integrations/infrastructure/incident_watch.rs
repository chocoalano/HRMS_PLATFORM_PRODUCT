//! What the system needs to watch the incidents: whom to tell, and how much waits in the queue of
//! failed items.

use crate::domains::integrations::application::ports::{Bell, DeadLetters, FailedItems};
use crate::domains::integrations::domain::LIST_MAX;
use crate::domains::integrations::infrastructure::dead_letters_accounting::AccountingDeadLetters;
use crate::domains::integrations::infrastructure::dead_letters_inbox::InboxDeadLetters;
use crate::domains::integrations::infrastructure::dead_letters_notifications::NotificationDeadLetters;
use crate::domains::integrations::infrastructure::dead_letters_outbox::OutboxDeadLetters;
use crate::domains::integrations::infrastructure::dead_letters_webhooks::WebhookDeadLetters;
use crate::shared::auth::access::permission;
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

/// The bells of those who manage integrations over the whole company.
pub struct BellManagers;

impl Bell for BellManagers {
    async fn tell_managers(&self, tenant: &Tenant, key: &str, title: &str) -> laravel::Result<()> {
        let notice = Notice { key, title, link: None };

        notifications::deliver_to_holders(tenant, permission::INTEGRATIONS_MANAGE, &[], &notice).await
    }

    async fn settle(&self, tenant: &Tenant, key: &str) -> laravel::Result<()> {
        notifications::settle(tenant, key).await
    }
}

/// The failed items of the five sources, as many as the queue shows of each.
pub struct FailedCounts;

impl FailedItems for FailedCounts {
    async fn total(&self, tenant: &Tenant) -> laravel::Result<u64> {
        let sources: [&dyn DeadLetters; 5] = [
            &OutboxDeadLetters,
            &WebhookDeadLetters,
            &AccountingDeadLetters,
            &InboxDeadLetters,
            &NotificationDeadLetters,
        ];
        let mut total = 0;
        for source in sources {
            total += source.failed(tenant, LIST_MAX).await?.len() as u64;
        }

        Ok(total)
    }
}
