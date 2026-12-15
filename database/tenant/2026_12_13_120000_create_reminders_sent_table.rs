//! Which notices about something running out have gone out, so that each goes out once however
//! often the reminder runs. A row names the thing, its last day and how far ahead the notice was.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reminders_sent", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("kind").length(20);
            table.big_integer("subject_id");
            table.date("due_on");
            table.big_integer("step");
            table.timestamps();

            table.unique(["tenant_id", "kind", "subject_id", "due_on", "step"]);
        })
        .await
}
