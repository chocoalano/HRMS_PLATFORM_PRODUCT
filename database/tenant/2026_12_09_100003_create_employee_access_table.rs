//! Whether each employee has been given a login at the platform. An employee with no row was never
//! asked for; "active" isn't stored, it is an employee whose account is linked.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employee_access", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            // The address the platform was asked about, which is what a revocation has to name.
            table.string("email");
            table.string("status").length(32);
            table.string("message").nullable();
            table.timestamps();

            table.unique(["tenant_id", "employee_id"]);
        })
        .await
}
