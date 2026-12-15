//! The letters HR writes once and fills in per employee, with `{{…}}` where a value goes.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("document_templates", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(120);
            table.string("kind").length(20);
            table.text("body");
            table.timestamps();

            table.unique(["tenant_id", "name"]);
        })
        .await
}
