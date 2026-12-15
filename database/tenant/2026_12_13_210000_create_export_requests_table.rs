//! Requests for the file of identity numbers: who asked and what for, who decided, and until when
//! an approval lets the file be taken. The file itself is never kept.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("export_requests", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("requested_by_sub");
            table.string("purpose").length(200);
            table.string("format").length(10);
            table.string("status_filter").length(20).nullable();
            table.string("decision").length(10);
            table.string("decided_by_sub").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "id"]);
        })
        .await
}
