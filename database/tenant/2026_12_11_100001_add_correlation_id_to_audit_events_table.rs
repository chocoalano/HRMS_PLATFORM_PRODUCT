//! Ties an audit entry and an event to the request behind them.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("audit_events", |table| {
            table.string("correlation_id").length(64).nullable();
        })
        .await
}
