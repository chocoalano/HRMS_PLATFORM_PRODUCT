//! What a tenant decided about the catalog of metrics that is in the code: who owns each metric, and
//! which version of it was certified and by whom, and the few settings of analytics. A metric nobody
//! decided about has no row, and a tenant that saved no settings has the code's.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("analytics_metric_certifications", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("metric_key").length(48);
            table.integer("version").default(1);
            table.string("state").length(12).default("draft");
            table.string("owner_sub").nullable();
            table.string("certified_by_sub").nullable();
            table.timestamp("certified_at").nullable();
            table.string("validation_note").length(500).default("");
            table.timestamps();

            table.unique(["tenant_id", "metric_key"]);
        })
        .await?;
    tx.schema()
        .create("analytics_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.integer("privacy_threshold").default(5);
            table.integer("output_retention_days").default(7);
            table.boolean("confidential_needs_approval").default(false);
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await
}
