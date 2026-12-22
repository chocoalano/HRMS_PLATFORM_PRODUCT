//! Conversations: 1-on-1 meetings between a manager and a report, what they agreed to do, the
//! manager's own notes, and feedback.
//!
//! A meeting and a piece of feedback name the accounts they were written for, beside the employee
//! records, so that pointing a record at another account does not hand over what was written.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("performance_meetings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("manager_employee_id");
            table.big_integer("report_employee_id");
            table.string("manager_sub");
            table.string("report_sub");
            table.date("scheduled_on");
            table.string("scheduled_time").length(5).nullable();
            table.string("status").length(10);
            // Both encrypted.
            table.text("agenda").nullable();
            table.text("shared_notes").nullable();
            // Goes up with every change of the content, so that one person cannot silently
            // overwrite what the other has just written.
            table.integer("revision");
            table.string("created_by_sub");
            table.string("client_key").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
            table.index(["tenant_id", "manager_employee_id"]);
            table.index(["tenant_id", "report_employee_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_private_notes", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("meeting_id");
            // The account that wrote it, which alone is ever shown it.
            table.string("author_sub");
            table.text("body");
            table.timestamps();

            table.unique(["tenant_id", "meeting_id", "author_sub"]);
        })
        .await?;
    tx.schema()
        .create("performance_action_items", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("meeting_id");
            table.big_integer("owner_employee_id");
            table.text("title");
            table.date("due_on");
            table.string("status").length(10);
            table.date("created_on");
            table.date("done_on").nullable();
            table.string("created_by_sub");
            table.string("client_key").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
            table.index(["tenant_id", "meeting_id"]);
            table.index(["tenant_id", "status", "due_on"]);
        })
        .await?;
    tx.schema()
        .create("performance_feedback", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("author_employee_id");
            table.string("author_sub");
            table.big_integer("recipient_employee_id");
            table.string("recipient_sub");
            table.string("visibility").length(10);
            table.text("body");
            table.date("given_on");
            table.string("client_key").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "author_sub", "client_key"]);
            table.index(["tenant_id", "recipient_employee_id"]);
            table.index(["tenant_id", "visibility", "id"]);
        })
        .await?;

    Ok(())
}
