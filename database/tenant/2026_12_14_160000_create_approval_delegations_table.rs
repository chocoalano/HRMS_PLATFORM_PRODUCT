//! Who approves in a manager's place for a while.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("approval_delegations", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("manager_id");
            table.big_integer("delegate_id");
            table.date("starts_on");
            table.date("ends_on");
            table.string("reason").length(500);
            table.string("created_by_sub");
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "manager_id"]);
        })
        .await
}
