//! A letter filled in for one employee and where its signing stands. The text is kept as it was
//! filled in, encrypted: it may hold an identity number.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("signature_requests", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("title").length(120);
            table.string("kind").length(20);
            table.text("letter");
            table.string("state").length(20);
            table.string("provider").length(30);
            table.string("provider_reference").length(80).nullable();
            table.string("requested_by_sub");
            table.string("hr_name").nullable();
            table.timestamp("hr_signed_at").nullable();
            table.timestamp("viewed_at").nullable();
            table.string("signer_name").nullable();
            table.timestamp("signed_at").nullable();
            table.timestamp("declined_at").nullable();
            table.string("decline_reason").length(500).nullable();
            table.big_integer("document_id").nullable();
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
            table.unique(["tenant_id", "provider_reference"]);
        })
        .await
}
