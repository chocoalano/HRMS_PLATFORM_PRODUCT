//! What is kept about a change. Nothing secret, and no full address: it may hold a token.

use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    EndpointSaved,
    EndpointTested,
    DeliveryFailed,
    DeliveryResent,
    ReaderSaved,
    ReceiptSent,
    SubscriptionSaved,
    SubscriptionActivated,
    SubscriptionDeactivated,
    SubscriptionSecretRotated,
    WebhookFailed,
    WebhookResent,
    InboxDead,
    DeadLetterResent,
    DeadLetterDiscarded,
    ReconciliationRun,
    ReconciliationRedelivered,
    IncidentOpened,
    IncidentAcknowledged,
    IncidentMitigated,
    IncidentResolved,
    SlaTargetsSet,
    RetentionPurged,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EndpointSaved => "integrations.endpoint_saved",
            Self::EndpointTested => "integrations.endpoint_tested",
            Self::DeliveryFailed => "integrations.delivery_failed",
            Self::DeliveryResent => "integrations.delivery_resent",
            Self::ReaderSaved => "integrations.reader_saved",
            Self::ReceiptSent => "integrations.receipt_sent",
            Self::SubscriptionSaved => "integrations.subscription_saved",
            Self::SubscriptionActivated => "integrations.subscription_activated",
            Self::SubscriptionDeactivated => "integrations.subscription_deactivated",
            Self::SubscriptionSecretRotated => "integrations.subscription_secret_rotated",
            Self::WebhookFailed => "integrations.webhook_failed",
            Self::WebhookResent => "integrations.webhook_resent",
            Self::InboxDead => "integrations.inbox_dead",
            Self::DeadLetterResent => "integrations.dead_letter_resent",
            Self::DeadLetterDiscarded => "integrations.dead_letter_discarded",
            Self::ReconciliationRun => "integrations.reconciliation_run",
            Self::ReconciliationRedelivered => "integrations.reconciliation_redelivered",
            Self::IncidentOpened => "integrations.incident_opened",
            Self::IncidentAcknowledged => "integrations.incident_acknowledged",
            Self::IncidentMitigated => "integrations.incident_mitigated",
            Self::IncidentResolved => "integrations.incident_resolved",
            Self::SlaTargetsSet => "integrations.sla_targets_set",
            Self::RetentionPurged => "integrations.retention_purged",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
