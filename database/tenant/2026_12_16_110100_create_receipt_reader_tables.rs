//! Reading receipts: whether a tenant sends receipt files to a reader, and what the reader made of
//! the receipts of claims. Off until a person who may declares that the files may leave. The
//! reader's secret is sealed with the application's key and never read back to a page.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("receipt_reader_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.boolean("enabled").default(false);
            table.string("provider").length(12).default("sandbox");
            table.string("url").length(500).nullable();
            table.text("signing_secret").nullable();
            table.string("sandbox_outcome").length(10).default("read");
            table.string("declared_by_sub").nullable();
            table.timestamp("declared_at").nullable();
            table.string("declaration_version").length(40).nullable();
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("reimbursement_receipt_readings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("sha256").length(64);
            table.string("provider").length(12);
            table.string("merchant").length(150).nullable();
            table.date("receipt_date").nullable();
            table.big_integer("total").nullable();
            table.integer("confidence_bps").nullable();
            table.big_integer("claim_id").nullable();
            table.timestamps();

            table.unique(["tenant_id", "employee_id", "sha256"]);
        })
        .await
}
