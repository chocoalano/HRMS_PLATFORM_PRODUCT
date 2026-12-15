//! The notices already sent, in PostgreSQL.

use laravel::model::create;

use super::records::ReminderSent as Row;
use crate::domains::employees::domain::Reminder;
use crate::domains::employees::domain::repositories::ReminderRepository;
use crate::shared::tenancy::TenantScope;

pub struct PostgresReminderRepository;

impl ReminderRepository for PostgresReminderRepository {
    async fn was_sent(&self, scope: TenantScope, reminder: &Reminder) -> laravel::Result<bool> {
        Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::kind.eq(reminder.kind)
                    & Row::subject_id.eq(reminder.subject_id)
                    & Row::due_on.eq(reminder.due_on)
                    & Row::step.eq(reminder.step),
            )
            .exists()
            .await
    }

    async fn mark_sent(&self, scope: TenantScope, reminder: &Reminder) -> laravel::Result<()> {
        create!(Row {
            tenant_id: scope.id(),
            kind: reminder.kind,
            subject_id: reminder.subject_id,
            due_on: reminder.due_on,
            step: reminder.step,
        })
        .await?;

        Ok(())
    }
}
