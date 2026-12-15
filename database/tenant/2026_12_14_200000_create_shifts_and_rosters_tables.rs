//! Shift templates, and who is due for which on what day.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("shifts", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("code").length(20);
            table.string("name").length(100);
            table.integer("start_minute");
            table.integer("end_minute");
            table.integer("break_minutes");
            table.integer("tolerance_minutes");
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.index("tenant_id");
        })
        .await?;

    tx.schema()
        .create("roster_entries", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.date("work_date");
            table.big_integer("shift_id").nullable();
            table.integer("start_minute").nullable();
            table.integer("end_minute").nullable();
            table.integer("break_minutes");
            table.integer("tolerance_minutes");
            table.timestamp("alerted_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "employee_id", "work_date", "shift_id"]);
            table.index(["tenant_id", "work_date"]);
        })
        .await
}
