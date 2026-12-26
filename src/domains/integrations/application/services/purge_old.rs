//! Lets go of what the integrations keep once it is over and old, one tenant at a time. What waits
//! for something is not touched, and neither is the audit trail. Run it as often as you like.

use serde_json::json;

use crate::domains::integrations::application::ports::{Journal, RetentionPorts};
use crate::domains::integrations::domain::repositories::RetentionRepository;
use crate::domains::integrations::domain::retention::{Cutoffs, Purged};
use crate::domains::integrations::domain::{AuditAction, AuditEntry};
use crate::shared::tenancy::{Tenant, TenantScope};
use laravel::time::Timestamp;

/// Removes what has been over for longer than its kind is kept, as of `now`, and says in the trail how
/// many of each went. It says nothing when nothing did, and never what they held.
pub async fn purge(ports: &impl RetentionPorts, tenant: &Tenant, now: Timestamp) -> laravel::Result<Purged> {
    let scope = TenantScope::of(tenant);
    let cutoffs = Cutoffs::at(now);

    laravel::db::transaction(async |_| {
        let retention = ports.retention();
        let purged = Purged {
            webhook_deliveries: retention.purge_webhook_deliveries(scope, &cutoffs).await?,
            inbox_events: retention.purge_inbox_events(scope, &cutoffs).await?,
            dead_letter_actions: retention.purge_dead_letter_actions(scope, &cutoffs).await?,
            reconciliation_runs: retention.purge_reconciliation_runs(scope, &cutoffs).await?,
            resolved_incidents: retention.purge_resolved_incidents(scope, &cutoffs).await?,
        };
        if purged.total() > 0 {
            let entry = AuditEntry {
                action: AuditAction::RetentionPurged,
                subject: "integrations:retention".to_owned(),
                meta: json!({
                    "dead_letter_actions": purged.dead_letter_actions,
                    "inbox_events": purged.inbox_events,
                    "reconciliation_runs": purged.reconciliation_runs,
                    "resolved_incidents": purged.resolved_incidents,
                    "webhook_deliveries": purged.webhook_deliveries,
                }),
            };
            ports.journal().audit(tenant, None, entry).await?;
        }

        Ok(purged)
    })
    .await
}
