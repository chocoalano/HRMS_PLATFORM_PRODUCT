//! Where people may clock in, and who belongs where.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attendance_sites", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(100);
            table.big_integer("branch_id").nullable();
            table.double("latitude");
            table.double("longitude");
            table.integer("radius_m");
            table.string("zone").length(8);
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.index("tenant_id");
        })
        .await?;

    tx.schema()
        .create("site_assignments", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.big_integer("site_id");
            table.boolean("flexible");
            table.date("starts_on");
            table.date("ends_on").nullable();
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
        })
        .await
}
