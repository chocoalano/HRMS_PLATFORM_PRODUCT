//! Candidates and the consent that allows keeping their data. Emails and phone numbers are
//! encrypted, and found by a keyed hash; CVs and evidence are sealed on the private disk.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ats_candidates", |table| {
            table.id();
            table.big_integer("tenant_id");
            // Empty once the record is folded into another.
            table.string("full_name").length(150);
            table.text("email").nullable();
            table.string("email_hash").length(64).nullable();
            table.text("phone").nullable();
            table.string("phone_hash").length(64).nullable();
            table.date("birth_date").nullable();
            table.string("source").length(20);
            table.string("source_note").length(300);
            table.string("cv_path").nullable();
            table.string("cv_name").length(120).nullable();
            table.string("cv_mime").length(100).nullable();
            table.string("cv_sha256").length(64).nullable();
            table.string("status").length(12);
            table.boolean("talent_pool").default(false);
            // When the retention clock started: rejected, withdrawn or not taken further.
            table.date("closed_on").nullable();
            table.big_integer("merged_into_id").nullable();
            // What the form that made it was opened with, so that sending it twice makes one.
            table.string("client_key").length(64).nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
            table.index(["tenant_id", "email_hash"]);
            table.index(["tenant_id", "phone_hash"]);
            table.index(["tenant_id", "birth_date"]);
            table.index(["tenant_id", "status"]);
        })
        .await?;
    tx.schema()
        .create("ats_consents", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("candidate_id");
            table.string("text_version").length(40);
            table.string("method").length(20);
            table.date("obtained_on");
            table.date("expires_on");
            table.string("evidence_path").nullable();
            table.string("evidence_mime").length(100).nullable();
            table.string("evidence_sha256").length(64).nullable();
            table.string("recorded_by_sub");
            table.timestamps();

            table.index(["tenant_id", "candidate_id"]);
        })
        .await
}
