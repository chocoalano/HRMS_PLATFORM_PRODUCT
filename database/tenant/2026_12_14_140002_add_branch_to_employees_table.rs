//! Where someone works. The branch belongs to the platform's `core` schema, so this carries no
//! foreign key; the name is kept as it was when they were put there.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employees", |table| {
            table.big_integer("branch_id").nullable();
            table.string("branch").nullable();
        })
        .await
}
