//! Where a tenant's payroll hand-over is sent for its accounting system, and what was sent. The
//! signing secret is kept sealed with the application's key and is never read back to a page. A
//! delivery keeps the body it was made with, so that sending it again changes nothing.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("accounting_endpoints", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("url").length(500);
            table.text("signing_secret");
            table.boolean("active").default(true);
            table.timestamp("last_test_at").nullable();
            table.integer("last_test_status").nullable();
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("accounting_deliveries", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("event_name").length(80);
            table.string("idempotency_key").length(160);
            table.string("subject").length(160);
            table.text("body");
            table.string("correlation_id").length(64).nullable();
            table.string("status").length(10);
            table.integer("attempts").default(0);
            table.integer("resends").default(0);
            table.timestamp("next_attempt_at").nullable();
            table.timestamp("last_attempt_at").nullable();
            table.integer("last_status").nullable();
            table.string("last_error").length(200).nullable();
            table.timestamp("accepted_at").nullable();
            table.timestamp("failed_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "idempotency_key"]);
            table.index(["tenant_id", "status", "next_attempt_at"]);
        })
        .await
}
