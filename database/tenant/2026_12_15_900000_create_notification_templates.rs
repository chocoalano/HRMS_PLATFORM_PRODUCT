//! How a company words the email of each kind of notice, and which kinds it marks as important.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notification_templates", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("kind").length(20);
            table.boolean("important");
            table.string("subject").length(200).nullable();
            table.string("intro").length(1000).nullable();
            table.timestamps();

            table.unique(["tenant_id", "kind"]);
        })
        .await
}
