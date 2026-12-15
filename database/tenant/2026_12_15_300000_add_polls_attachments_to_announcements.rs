//! A poll, a file and a time to go out by itself, and one vote a person in each poll.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("announcements", |table| {
            table.string("poll_question").length(200).nullable();
            table.text("poll_options").nullable();
            table.string("attachment_path").nullable();
            table.string("attachment_name").nullable();
            table.timestamp("publish_at").nullable();
        })
        .await?;
    tx.schema()
        .create("announcement_votes", |table| {
            table.id();
            table.big_integer("tenant_id");
            table
                .foreign_id("announcement_id")
                .references("announcements")
                .cascade_on_delete();
            table.big_integer("employee_id");
            table.integer("choice");
            table.timestamps();

            table.unique(["tenant_id", "announcement_id", "employee_id"]);
        })
        .await
}
