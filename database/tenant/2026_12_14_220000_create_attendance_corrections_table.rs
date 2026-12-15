//! What someone says a day really was, and what was decided about it. The punches stay as they are.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attendance_corrections", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.date("work_date");
            table.big_integer("roster_entry_id").nullable();
            table.timestamp("clock_in").nullable();
            table.timestamp("clock_out").nullable();
            table.string("reason").length(500);
            table.string("evidence_path").nullable();
            table.string("evidence_name").nullable();
            table.string("status").length(10);
            table.string("requested_by_sub");
            table.string("decided_by_sub").nullable();
            table.timestamp("decided_at").nullable();
            table.string("decision_note").length(300).nullable();
            table.timestamps();

            table.index(["tenant_id", "employee_id", "work_date"]);
            table.index(["tenant_id", "status"]);
        })
        .await
}
