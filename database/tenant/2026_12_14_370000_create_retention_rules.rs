//! How long old records are kept, for the kinds someone chose a limit for. No row means forever.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("retention_rules", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("subject").length(30);
            table.integer("years");
            table.timestamps();

            table.unique(["tenant_id", "subject"]);
        })
        .await
}
