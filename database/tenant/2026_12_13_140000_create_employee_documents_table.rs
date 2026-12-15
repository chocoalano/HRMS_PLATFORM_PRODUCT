//! An employee's papers. The file itself is on the private disk, encrypted; the row says what it is.
//! A removed one is only marked, so that the file and who put it there stay answerable.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employee_documents", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.string("kind").length(20);
            table.string("name").length(200);
            table.string("mime").length(50);
            table.big_integer("size");
            table.string("sha256").length(64);
            table.string("path").length(200);
            table.date("expires_on").nullable();
            table.string("uploaded_by_sub");
            table.timestamp("deleted_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
            table.index(["tenant_id", "expires_on"]);
        })
        .await
}
