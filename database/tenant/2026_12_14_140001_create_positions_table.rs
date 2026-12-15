//! Job positions, each with its level and, when the company plans it, how many may hold it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("positions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("code").length(20);
            table.string("title").length(100);
            table.integer("level");
            table.big_integer("department_id").nullable();
            table.integer("quota").nullable();
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "code"]);
            table.index(["tenant_id", "department_id"]);
        })
        .await
}
