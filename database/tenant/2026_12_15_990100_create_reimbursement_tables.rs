//! The kinds of expense a tenant reimburses, with their limits, and what was claimed.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reimbursement_categories", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(80);
            table.big_integer("per_claim").nullable();
            table.big_integer("per_month").nullable();
            table.big_integer("per_year").nullable();
            table.boolean("needs_receipt");
            table.boolean("taxable");
            table.integer("min_service_months");
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "name"]);
        })
        .await?;
    tx.schema()
        .create("reimbursement_claims", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.foreign_id("category_id").references("reimbursement_categories");
            table.big_integer("amount");
            table.date("expense_date");
            table.string("description").length(500);
            table.string("receipt_name").nullable();
            table.string("receipt_path").nullable();
            table.string("receipt_sha256").length(64).nullable();
            table.string("status").length(10);
            table.string("requested_by_sub");
            table.big_integer("cutoff_id").nullable();
            table.timestamp("paid_at").nullable();
            table.string("paid_ref").length(100).nullable();
            table.string("paid_by_sub").nullable();
            table.timestamps();

            table.index(["tenant_id", "status"]);
            table.index(["tenant_id", "employee_id", "expense_date"]);
            table.index(["tenant_id", "receipt_sha256"]);
        })
        .await
}
