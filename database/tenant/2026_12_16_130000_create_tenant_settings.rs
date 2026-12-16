//! What a tenant sets once for the whole company, starting with the time zone its calendar days
//! are read by. A tenant that never set it has no row and is read by the product's default,
//! `Asia/Jakarta`; nothing already stored is rewritten.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenant_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("time_zone").length(64).default("Asia/Jakarta");
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await
}
