//! What the envelope of an event (spec version 1) says that a row of the outbox did not: the id of
//! the request behind it, which is not the correlation id a caller may have chosen, and the version
//! the name ends in. Both are empty on the rows written before, which read their version from the
//! name; nothing is rewritten, so the relay and the pending rows are untouched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("outbox_events", |table| {
            table.string("causation_id").length(64).nullable();
            table.integer("event_version").nullable();
        })
        .await
}
