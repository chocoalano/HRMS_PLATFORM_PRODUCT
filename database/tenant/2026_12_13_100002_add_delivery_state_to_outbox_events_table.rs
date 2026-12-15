//! What the relay needs to try an event again, and to give up on one.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("outbox_events", |table| {
            table.integer("attempts").default(0);
            table.timestamp("next_attempt_at").nullable();
            table.timestamp("failed_at").nullable();
            table.string("last_error").nullable();
        })
        .await
}
