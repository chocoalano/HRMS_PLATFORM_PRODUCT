//! What an access was for, and the indexes that the reader of the trail and the detection of unusual
//! access look it up by. Adding a column and an index does not touch a row, so the triggers that refuse
//! an `UPDATE`, a `DELETE` and a `TRUNCATE` stay as they are, and keep refusing.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("audit_events", |table| {
            table.string("purpose").length(200).nullable();
        })
        .await?;
    for index in [
        "CREATE INDEX audit_events_tenant_id_action_id_index ON audit_events (tenant_id, action, id)",
        "CREATE INDEX audit_events_tenant_id_actor_sub_id_index ON audit_events (tenant_id, actor_sub, id)",
        "CREATE INDEX audit_events_tenant_id_correlation_id_index ON audit_events (tenant_id, correlation_id)",
    ] {
        tx.query(index).statement().await?;
    }

    Ok(())
}
