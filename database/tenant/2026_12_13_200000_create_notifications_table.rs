//! What waits in each person's bell. `key` says what it is about, so it is told once.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notifications", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("user_sub");
            table.string("key").length(120);
            table.string("title").length(400);
            table.string("link").nullable();
            table.timestamp("read_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "user_sub", "key"]);
            table.index(["tenant_id", "user_sub", "read_at"]);
        })
        .await
}
