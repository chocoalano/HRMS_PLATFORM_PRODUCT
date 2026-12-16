//! Machines that send on their own, without an adapter.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("attendance_machines", |table| {
            table.string("serial_number").length(40).nullable();
            table.text("allowed_networks").nullable();
            table.boolean("reads_status").default(false);
            table.string("upload_stamp").length(20).nullable();
            table.jsonb("unknown_pins").nullable();
            table.timestamp("clock_set_at").nullable();
            table.boolean("resend_asked").default(false);
        })
        .await
}
