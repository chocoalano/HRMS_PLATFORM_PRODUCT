//! The departments of a company, one under another. An archived one keeps its code.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("departments", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("code").length(20);
            table.string("name").length(100);
            table.big_integer("parent_id").nullable();
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "code"]);
            table.index(["tenant_id", "parent_id"]);
        })
        .await
}
