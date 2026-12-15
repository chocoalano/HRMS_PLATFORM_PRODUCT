//! What changes in someone's employment, each with the day it takes effect and why. A row is never
//! removed: one still waiting can be cancelled, one already applied is corrected by another.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employment_changes", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.string("employment_type").length(20);
            table.string("position").length(100).nullable();
            table.string("department").length(100).nullable();
            table.date("contract_end").nullable();
            table.date("effective_date");
            table.string("reason").length(500);
            table.string("recorded_by_sub");
            table.timestamp("applied_at").nullable();
            table.timestamp("cancelled_at").nullable();
            table.string("cancel_reason").length(500).nullable();
            table.timestamps();

            table.index(["tenant_id", "employee_id", "effective_date"]);
            table.index(["tenant_id", "applied_at", "effective_date"]);
        })
        .await
}
