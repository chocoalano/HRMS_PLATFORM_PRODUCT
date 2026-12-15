//! What a person asked to have changed on their own record. `data` is sealed with the
//! application's key: it may hold the numbers that identify them.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("profile_change_requests", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.string("requested_by_sub");
            table.text("data");
            table.string("evidence_path").nullable();
            table.string("evidence_name").nullable();
            table.string("evidence_mime").length(100).nullable();
            table.string("state").length(10);
            table.string("note").length(300).nullable();
            table.string("decided_by_sub").nullable();
            table.timestamp("decided_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
            table.index(["tenant_id", "state"]);
        })
        .await
}
