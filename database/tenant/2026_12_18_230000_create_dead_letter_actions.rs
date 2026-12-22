//! What a person set aside in the queue of failed deliveries, and why. One row for each item set
//! aside; the item itself stays where it was. An event of the outbox has no status column, so this
//! row is all that marks it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("dead_letter_actions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("source").length(20);
            table.big_integer("item_id");
            table.string("reference").length(160);
            table.string("reason").length(500);
            table.string("actor_sub");
            table.timestamps();

            table.unique(["tenant_id", "source", "item_id"]);
        })
        .await?;

    Ok(())
}
