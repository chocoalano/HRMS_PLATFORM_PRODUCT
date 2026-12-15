//! Attendance machines, and the number each one knows a person by.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attendance_machines", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("site_id");
            table.string("name").length(100);
            table.text("secret");
            table.timestamp("last_seen_at").nullable();
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.index(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("machine_pins", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("pin").length(20);
            table.timestamps();

            table.unique(["tenant_id", "pin"]);
            table.unique(["tenant_id", "employee_id"]);
        })
        .await
}
