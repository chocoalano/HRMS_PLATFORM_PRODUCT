//! The branches someone is limited to. No rows means no limit.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("branch_grants", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("user_id");
            table.big_integer("branch_id");
            table.timestamps();

            table.unique(["tenant_id", "user_id", "branch_id"]);
        })
        .await
}
