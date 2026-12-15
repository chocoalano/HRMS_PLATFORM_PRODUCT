//! The numbers that identify an employee to the state, an insurer or a bank. The application
//! encrypts `data` with its key, so the database holds no number in the clear. `nik_index` is a
//! keyed hash of the NIK, to find another record with the same one without decrypting them all.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employee_identities", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.text("data");
            table.string("nik_index").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "employee_id"]);
            table.index(["tenant_id", "nik_index"]);
        })
        .await
}
