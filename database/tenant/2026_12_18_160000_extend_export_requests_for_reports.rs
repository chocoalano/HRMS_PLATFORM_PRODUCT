//! Lets the requests for an export hold the export of a report too. The rows there are all of the
//! file of identity numbers, and stay so: `kind` says which a row is, and is `identity` for each
//! that was written before it. A report's export is a grant: it points at the run whose file it
//! gives, says how sensitive the report is, carries the mark that is printed on the file, and is
//! good for as many downloads as `max_downloads` says, once, unless it was taken back.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("export_requests", |table| {
            table.string("kind").length(10).default("identity");
            table.big_integer("report_run_id").nullable();
            table.string("classification").length(12).nullable();
            table.string("watermark").length(64).nullable();
            table.integer("max_downloads").default(1);
            table.integer("download_count").default(0);
            table.timestamp("revoked_at").nullable();
            table.timestamp("alerted_at").nullable();
        })
        .await?;
    tx.query("CREATE INDEX export_requests_tenant_id_kind_report_run_id_index ON export_requests (tenant_id, kind, report_run_id)")
        .statement()
        .await?;

    Ok(())
}
