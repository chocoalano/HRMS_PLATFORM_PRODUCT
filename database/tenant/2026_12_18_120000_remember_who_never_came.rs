//! Lets HR say, on a change that ends someone's employment, that they never came to work, so that the
//! seat they held in recruitment is given back when the change is applied.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employment_changes", |table| {
            table.boolean("never_started").default(false);
        })
        .await
}
