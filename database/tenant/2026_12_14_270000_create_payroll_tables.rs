//! Salaries from a day on, and the day of the month a period is cut off.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("salaries", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.date("effective_from");
            table.big_integer("basic");
            table.big_integer("fixed_allowance");
            table.big_integer("variable_allowance");
            table.string("grade").length(20).nullable();
            table.string("recorded_by_sub");
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("payroll_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.integer("cutoff_day").nullable();
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await
}
