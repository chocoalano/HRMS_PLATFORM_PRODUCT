//! The runs of custom reports. A run is a row that stays: it says who asked for what, which version
//! of the report, how far their view reached, and where the figures came from. Only the file of
//! its output has a life, and when it ends the row says so and keeps the rest.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("analytics_report_runs", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("public_id").length(36);
            table.big_integer("definition_id");
            table.integer("report_version");
            table.string("dataset").length(64);
            table.string("kind").length(10);
            table.string("status").length(12);
            table.string("requested_by_sub");
            table.json("params").default("{}");
            table.json("effective_scope").nullable();
            table.string("purpose").length(200).nullable();
            table.integer("row_count").nullable();
            table.timestamp("as_of").nullable();
            table.json("lineage").nullable();
            table.string("certification").length(16).nullable();
            table.string("output_file").nullable();
            table.timestamp("output_expires_at").nullable();
            table.string("error").length(200).nullable();
            table.string("correlation_id").length(64).nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();

            table.unique("public_id");
            table.index(["tenant_id", "definition_id"]);
            table.index(["tenant_id", "requested_by_sub"]);
            table.index(["tenant_id", "status", "output_expires_at"]);
        })
        .await
}
