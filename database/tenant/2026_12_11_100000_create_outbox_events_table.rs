//! What the rest of the platform is told about a change, written in the transaction that makes it,
//! so that a change and its event are kept or lost together. A relay sets `published_at` once it has
//! delivered one.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("outbox_events", |table| {
            table.id();
            // What a consumer tells two deliveries of one event apart by.
            table.string("event_id").length(36);
            table.big_integer("tenant_id");
            table.string("tenant_public_id").length(64);
            table.string("name").length(128);
            table.string("subject");
            table.json("payload");
            table.string("correlation_id").length(64).nullable();
            table.string("actor_sub").nullable();
            table.timestamp("occurred_at").use_current();
            table.timestamp("published_at").nullable();

            table.unique("event_id");
        })
        .await?;
    // The schema builder has no partial index.
    tx.query("CREATE INDEX outbox_events_unpublished_index ON outbox_events (id) WHERE published_at IS NULL")
        .unprepared()
        .await?;

    Ok(())
}
