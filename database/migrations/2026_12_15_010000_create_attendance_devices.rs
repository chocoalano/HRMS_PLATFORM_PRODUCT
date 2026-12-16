//! Which company each machine that sends on its own belongs to. Such a machine names only its
//! serial number, so this has to be known before its company's database can be opened.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attendance_devices", |table| {
            table.id();
            table.string("serial_number").length(40).unique();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.big_integer("machine_id");
            table.timestamps();

            table.index(["tenant_id", "machine_id"]);
        })
        .await
}
