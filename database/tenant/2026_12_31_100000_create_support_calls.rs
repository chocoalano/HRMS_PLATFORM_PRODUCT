//! The orders the platform's support staff have called with, so that each is taken once. The `jti` of
//! an order is written here before anything is done, whatever comes of it: an order that was refused
//! by a rule of the business is as spent as one that worked.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("support_calls", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("jti").length(64);
            table.string("operation").length(64);
            table.string("actor_sub");
            table.string("ticket").length(120);
            table.big_integer("run_id");
            table.string("status").length(16);
            table.integer("http_status").nullable();
            table.timestamps();

            table.unique(["tenant_id", "jti"]);
            table.index(["tenant_id", "id"]);
        })
        .await
}
