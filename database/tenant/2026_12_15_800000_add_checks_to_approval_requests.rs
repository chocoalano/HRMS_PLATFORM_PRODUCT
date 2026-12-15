//! How a request stood against the rules when it was made, for whoever answers it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("approval_requests", |table| {
            table.json("checks").nullable();
        })
        .await
}
