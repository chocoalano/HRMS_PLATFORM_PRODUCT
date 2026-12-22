//! What other systems send in, one row per consumer and event, processed afterwards. The body is
//! kept sealed with the application's key.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("inbox_events", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("consumer").length(40);
            table.string("provider").length(40);
            table.string("event_id").length(120);
            table.string("status").length(10);
            table.integer("attempts").default(0);
            table.text("payload");
            table.string("result").length(10).nullable();
            table.string("error").length(200).nullable();
            table.string("correlation_id").length(64).nullable();
            table.timestamp("received_at");
            table.timestamp("next_attempt_at").nullable();
            table.timestamp("last_attempt_at").nullable();
            table.timestamp("processed_at").nullable();
            table.timestamp("dead_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "consumer", "event_id"]);
            table.index(["tenant_id", "status", "next_attempt_at"]);
        })
        .await?;

    Ok(())
}
