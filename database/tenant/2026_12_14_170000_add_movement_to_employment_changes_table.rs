//! What kind of movement a change is, where and under whom it places someone, and the second
//! person's decision. Rows from before this were in force without one, so they count as approved.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employment_changes", |table| {
            table.string("movement").length(20).default("correction");
            table.big_integer("branch_id").nullable();
            table.string("branch").length(100).nullable();
            table.big_integer("manager_id").nullable();
            table.string("approval").length(10).default("approved");
            table.string("decided_by_sub").nullable();
            table.timestamp("decided_at").nullable();
            table.string("decision_note").length(500).nullable();
            // The approval route as it stood when the change was approved, as JSON.
            table.text("route_snapshot").nullable();
        })
        .await
}
