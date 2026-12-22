//! What recruitment reports on and what ends the keeping of a candidate: how long a record is kept,
//! what a candidate asked to have removed, where a requisition was published and what each source
//! cost. A candidate's record says when its files and free text were removed, and may hold a CV
//! without contacts for those who interview.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ats_retention_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.integer("months");
            table.string("mode").length(10);
            table.string("updated_by_sub");
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("ats_data_requests", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("candidate_id");
            table.string("kind").length(12);
            table.string("method").length(10);
            table.date("received_on");
            table.string("recorded_by_sub");
            table.timestamp("cancelled_at").nullable();
            table.timestamp("fulfilled_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "candidate_id"]);
        })
        .await?;
    tx.schema()
        .alter("ats_consents", |table| {
            // Set while a request to withdraw or to erase takes the consent back.
            table.big_integer("withdrawn_by_request_id").nullable();
        })
        .await?;
    tx.schema()
        .alter("ats_candidates", |table| {
            table.date("purged_on").nullable();
            table.string("shared_cv_path").nullable();
            table.string("shared_cv_name").nullable();
            table.string("shared_cv_mime").length(100).nullable();
            table.string("shared_cv_sha256").length(64).nullable();
        })
        .await?;
    tx.schema()
        .create("ats_channel_posts", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("requisition_id");
            table.string("channel").length(80);
            table.string("link").length(500).nullable();
            table.date("posted_on");
            table.string("created_by_sub");
            table.string("client_key").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
            table.index(["tenant_id", "requisition_id"]);
        })
        .await?;
    tx.schema()
        .create("ats_source_costs", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("source").length(20);
            table.big_integer("amount");
            table.date("spent_on");
            table.string("note").length(200);
            table.string("recorded_by_sub");
            table.string("client_key").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "recorded_by_sub", "client_key"]);
            table.index(["tenant_id", "spent_on"]);
        })
        .await?;
    tx.schema()
        .alter("ats_interviews", |table| {
            // Goes up each time the interview is moved, so that a calendar replaces what it has.
            table.integer("revision").default(0);
        })
        .await?;
    tx.schema()
        .alter("ats_interviewers", |table| {
            table.date("reminded_on").nullable();
        })
        .await?;

    Ok(())
}
