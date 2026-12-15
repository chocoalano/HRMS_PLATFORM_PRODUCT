//! The provider's events already taken in, so that one delivered again changes nothing.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("signature_events", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("provider").length(30);
            table.string("event_id").length(120);
            table.timestamps();

            table.unique(["tenant_id", "provider", "event_id"]);
        })
        .await
}
