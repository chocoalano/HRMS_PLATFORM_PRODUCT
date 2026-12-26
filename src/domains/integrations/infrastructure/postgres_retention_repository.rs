//! What the integrations let go of, as `DELETE`s that name the tenant and the end a row has come to.

use super::records::{InboxEventRow, ReconciliationRunRow, SupportIncidentRow, WebhookDeliveryRow};
use crate::domains::integrations::domain::repositories::RetentionRepository;
use crate::domains::integrations::domain::retention::Cutoffs;
use crate::domains::integrations::domain::{InboxStatus, IncidentStatus, WebhookStatus};
use crate::shared::events::{DeadLetterAction, OUTBOX};
use crate::shared::tenancy::TenantScope;

pub struct PostgresRetentionRepository;

fn text(status: &str) -> String {
    status.to_owned()
}

impl RetentionRepository for PostgresRetentionRepository {
    async fn purge_webhook_deliveries(&self, scope: TenantScope, cutoffs: &Cutoffs) -> laravel::Result<u64> {
        let mine = WebhookDeliveryRow::tenant_id.eq(scope.id());
        let accepted = WebhookDeliveryRow::query()
            .filter(
                mine.clone()
                    & WebhookDeliveryRow::status.eq(text(WebhookStatus::Accepted.as_str()))
                    & WebhookDeliveryRow::accepted_at.lt(cutoffs.webhook_deliveries),
            )
            .delete()
            .await?;
        // Set aside is not stamped on its own: the row was last written when the person did it.
        let discarded = WebhookDeliveryRow::query()
            .filter(
                mine & WebhookDeliveryRow::status.eq(text(WebhookStatus::Discarded.as_str()))
                    & WebhookDeliveryRow::updated_at.lt(cutoffs.webhook_deliveries),
            )
            .delete()
            .await?;

        Ok(accepted + discarded)
    }

    async fn purge_inbox_events(&self, scope: TenantScope, cutoffs: &Cutoffs) -> laravel::Result<u64> {
        let mine = InboxEventRow::tenant_id.eq(scope.id());
        let processed = InboxEventRow::query()
            .filter(
                mine.clone()
                    & InboxEventRow::status.eq(text(InboxStatus::Processed.as_str()))
                    & InboxEventRow::processed_at.lt(cutoffs.inbox_events),
            )
            .delete()
            .await?;
        let discarded = InboxEventRow::query()
            .filter(
                mine & InboxEventRow::status.eq(text(InboxStatus::Discarded.as_str()))
                    & InboxEventRow::updated_at.lt(cutoffs.inbox_events),
            )
            .delete()
            .await?;

        Ok(processed + discarded)
    }

    async fn purge_dead_letter_actions(&self, scope: TenantScope, cutoffs: &Cutoffs) -> laravel::Result<u64> {
        DeadLetterAction::query()
            .filter(
                DeadLetterAction::tenant_id.eq(scope.id())
                    & DeadLetterAction::source.ne(text(OUTBOX))
                    & DeadLetterAction::created_at.lt(cutoffs.dead_letter_actions),
            )
            .delete()
            .await
    }

    async fn purge_reconciliation_runs(&self, scope: TenantScope, cutoffs: &Cutoffs) -> laravel::Result<u64> {
        ReconciliationRunRow::query()
            .filter(
                ReconciliationRunRow::tenant_id.eq(scope.id())
                    & ReconciliationRunRow::created_at.lt(cutoffs.reconciliation_runs),
            )
            .delete()
            .await
    }

    async fn purge_resolved_incidents(&self, scope: TenantScope, cutoffs: &Cutoffs) -> laravel::Result<u64> {
        SupportIncidentRow::query()
            .filter(
                SupportIncidentRow::tenant_id.eq(scope.id())
                    & SupportIncidentRow::status.eq(text(IncidentStatus::Resolved.as_str()))
                    & SupportIncidentRow::resolved_at.lt(cutoffs.resolved_incidents),
            )
            .delete()
            .await
    }
}
