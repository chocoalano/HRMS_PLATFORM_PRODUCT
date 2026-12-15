//! Overtime asked for, and the tenant's rule of who earns none.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("overtime_rules", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("exempt_from_level").nullable();
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("overtime_requests", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.date("work_date");
            table.integer("start_minute");
            table.integer("end_minute");
            table.string("reason").length(500);
            table.string("status").length(10);
            table.string("requested_by_sub");
            table.timestamps();

            table.index(["tenant_id", "work_date"]);
            table.index(["tenant_id", "status"]);
        })
        .await
}
