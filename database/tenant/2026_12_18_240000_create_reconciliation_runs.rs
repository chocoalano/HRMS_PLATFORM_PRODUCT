//! What a run of the reconciliation found, and what it did: its kind (HRMS against its own outbox, or
//! against the list of event ids a subscriber gave), the subscription and the window it looked at,
//! who ran it, the counts, and the event ids that were missing or unknown. A run lets what was
//! missing be sent again once, which `redelivered_at` records. Nothing of an uploaded file is kept
//! but the ids it named that HRMS did not know.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reconciliation_runs", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("kind").length(10);
            table.big_integer("subscription_id").nullable();
            table.timestamp("window_from");
            table.timestamp("window_to");
            table.string("operator_sub");
            table.integer("published");
            table.integer("received").nullable();
            table.integer("matched");
            table.integer("missing");
            table.integer("unknown");
            table.integer("duplicates");
            table.integer("orphans");
            table.integer("recreated");
            table.json("missing_ids");
            table.json("unknown_ids");
            table.integer("redelivered").default(0);
            table.timestamp("redelivered_at").nullable();
            table.string("redelivered_by").nullable();
            table.timestamps();

            table.index(["tenant_id", "id"]);
        })
        .await?;

    Ok(())
}
