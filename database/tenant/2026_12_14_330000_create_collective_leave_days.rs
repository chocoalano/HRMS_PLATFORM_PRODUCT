//! Days the whole company takes off together.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("collective_leave_days", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.date("day");
            table.string("name").length(100);
            table.big_integer("leave_type_id").nullable();
            table.text("working_ids");
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "day"]);
        })
        .await
}
