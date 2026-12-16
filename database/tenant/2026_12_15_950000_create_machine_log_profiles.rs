//! How each company's machines lay out what they export.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("machine_log_profiles", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(100);
            table.jsonb("mapping");
            table.timestamps();

            table.unique(["tenant_id", "name"]);
        })
        .await
}
