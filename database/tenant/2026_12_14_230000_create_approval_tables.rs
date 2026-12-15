//! Requests for leave and overtime, the turns in which they are answered, and how many turns each
//! kind takes.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("approval_rules", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("subject").length(20);
            table.integer("levels");
            table.timestamps();

            table.unique(["tenant_id", "subject"]);
        })
        .await?;
    tx.schema()
        .create("approval_requests", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("subject").length(20);
            table.big_integer("subject_id");
            table.big_integer("employee_id");
            table.string("requested_by_sub");
            table.string("title").length(200);
            table.string("detail").length(1000);
            table.string("evidence_url").nullable();
            table.string("state").length(10);
            table.timestamps();

            table.unique(["tenant_id", "subject", "subject_id"]);
            table.index(["tenant_id", "state"]);
        })
        .await?;
    tx.schema()
        .create("approval_steps", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("request_id").references("approval_requests").cascade_on_delete();
            table.integer("level");
            table.big_integer("approver_id").nullable();
            table.big_integer("standing_in_for").nullable();
            table.boolean("approved").nullable();
            table.string("decided_by_sub").nullable();
            table.timestamp("decided_at").nullable();
            table.string("note").length(300).nullable();
            table.timestamps();

            table.unique(["tenant_id", "request_id", "level"]);
        })
        .await
}
