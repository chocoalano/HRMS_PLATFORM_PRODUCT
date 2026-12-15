//! What a person has confirmed about someone who left.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("offboarding_ticks", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("item");
            table.string("ticked_by_sub");
            table.string("ticked_by");
            table.timestamps();

            table.unique(["tenant_id", "employee_id", "item"]);
        })
        .await
}
