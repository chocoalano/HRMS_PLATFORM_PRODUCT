//! Offers made to candidates, version by version. The letter and the reason an offer ended are
//! encrypted: they are about a person. An application has at most one offer that still stands.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ats_offers", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("application_id");
            table.integer("version");
            table.string("status").length(20);
            table.string("job_title").length(150);
            // Gross rupiah a month, as payroll keeps pay.
            table.big_integer("salary");
            table.date("start_date");
            table.date("expires_on");
            table.big_integer("template_id");
            // As it was sent; none before that.
            table.text("letter").nullable();
            table.string("provider").length(40).nullable();
            table.string("provider_reference").nullable();
            table.big_integer("approval_request_id").nullable();
            table.text("response_reason").nullable();
            table.string("created_by_sub");
            table.string("sent_by_sub").nullable();
            table.timestamp("sent_at").nullable();
            table.timestamp("responded_at").nullable();
            table.date("reminded_on").nullable();
            // What the form that made it was opened with, so that sending it twice makes one.
            table.string("client_key").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "application_id", "version"]);
            table.unique(["tenant_id", "created_by_sub", "client_key"]);
            table.index(["tenant_id", "status"]);
        })
        .await?;
    tx.query(
        "CREATE UNIQUE INDEX ats_offers_one_live ON ats_offers (tenant_id, application_id) \
         WHERE status IN ('draft', 'pending_approval', 'approved', 'sent', 'accepted')",
    )
    .statement()
    .await?;

    Ok(())
}
