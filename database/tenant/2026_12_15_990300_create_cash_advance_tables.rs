//! The rules on cash advances, the advances themselves, and what is taken back each month.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cash_advance_policies", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.integer("ceiling_months");
            table.integer("max_tenor");
            table.integer("max_open");
            table.integer("min_service_months");
            table.integer("deduction_percent");
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("cash_advances", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.big_integer("principal");
            table.integer("tenor");
            table.string("reason").length(500);
            table.string("status").length(10);
            table.string("requested_by_sub");
            table.date("disbursed_on").nullable();
            table.string("disbursed_ref").length(100).nullable();
            table.string("disbursed_by_sub").nullable();
            table.date("settled_on").nullable();
            table.timestamps();

            table.index(["tenant_id", "status"]);
            table.index(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("cash_advance_installments", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("advance_id").references("cash_advances").cascade_on_delete();
            table.integer("number");
            table.string("period").length(7);
            table.big_integer("amount");
            table.string("status").length(10);
            table.big_integer("cutoff_id").nullable();
            table.string("note").length(200).nullable();
            table.timestamps();

            table.unique(["tenant_id", "advance_id", "number"]);
            table.index(["tenant_id", "status", "period"]);
            table.index(["tenant_id", "cutoff_id"]);
        })
        .await
}
