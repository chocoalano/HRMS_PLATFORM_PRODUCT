//! How long each of the other approval queues may wait before whoever decides is told again.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("approval_limits", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("queue").length(20);
            table.integer("hours");
            table.timestamps();

            table.unique(["tenant_id", "queue"]);
        })
        .await?;

    Ok(())
}
