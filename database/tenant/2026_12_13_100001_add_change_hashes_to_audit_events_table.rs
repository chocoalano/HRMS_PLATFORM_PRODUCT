//! A keyed fingerprint of a record before and after a change, never the values themselves.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("audit_events", |table| {
            table.string("before_hash").length(64).nullable();
            table.string("after_hash").length(64).nullable();
        })
        .await
}
