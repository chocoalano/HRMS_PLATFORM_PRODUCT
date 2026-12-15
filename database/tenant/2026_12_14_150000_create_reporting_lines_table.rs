//! Who reports to whom, from which day until which. A line is proposed and only holds once a second
//! person approves it; one with no manager says the employee has none from that day.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reporting_lines", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.big_integer("manager_id").nullable();
            table.string("kind").length(10);
            table.date("effective_from");
            table.date("effective_to").nullable();
            table.string("reason").length(500);
            table.string("recorded_by_sub");
            table.string("approval").length(10).default("pending");
            table.string("decided_by_sub").nullable();
            table.timestamp("decided_at").nullable();
            table.string("decision_note").length(500).nullable();
            table.boolean("prorate").default(false);
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
            table.index(["tenant_id", "approval"]);
        })
        .await
}
