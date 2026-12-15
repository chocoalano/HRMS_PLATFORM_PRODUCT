//! What the company has put in an employee's hands. A row stays after the return, so that who held
//! what, and in which state it came back, can still be answered.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employee_assets", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.string("kind").length(20);
            table.string("name").length(100);
            table.string("serial").length(100).nullable();
            table.string("condition").length(200).nullable();
            table.date("handed_over_on");
            table.date("returned_on").nullable();
            table.string("return_condition").length(200).nullable();
            table.string("recorded_by_sub");
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
            table.index(["tenant_id", "serial", "returned_on"]);
        })
        .await
}
