//! How each import went: the file, who sent it, what it wrote, or what was wrong with it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("import_runs", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("file_name").length(200);
            table.string("actor_sub");
            table.string("outcome").length(20);
            table.big_integer("created").default(0);
            table.big_integer("updated").default(0);
            table.json("errors");
            table.big_integer("error_count").default(0);
            table.timestamps();

            table.index(["tenant_id", "id"]);
        })
        .await
}
