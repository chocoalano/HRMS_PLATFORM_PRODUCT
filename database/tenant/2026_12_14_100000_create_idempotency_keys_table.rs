//! The answers already given to API writes, so that a call sent again is answered and not repeated.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("idempotency_keys", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("user_sub");
            table.string("key");
            table.string("fingerprint").length(64);
            table.integer("status").nullable();
            table.json("body").nullable();
            table.timestamps();

            table.unique(["tenant_id", "user_sub", "key"]);
        })
        .await
}
