//! Differences between HRMS and the list Finance or a branch keeps, each with an owner and a day by
//! which it should be settled. Rows stay after they are.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reconciliation_issues", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("source").length(20);
            table.string("employee_number").length(32);
            table.string("field").length(30);
            table.string("hrms_value").length(500).nullable();
            table.string("source_value").length(500).nullable();
            table.string("owner_sub").nullable();
            table.date("due_on");
            table.string("resolution").length(500).nullable();
            table.string("resolved_by_sub").nullable();
            table.timestamp("resolved_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "resolved_at", "due_on"]);
            table.index(["tenant_id", "source", "employee_number"]);
        })
        .await
}
