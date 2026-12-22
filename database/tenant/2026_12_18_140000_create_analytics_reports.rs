//! The reports a tenant composes from the datasets. A definition is renamed, shared and put away; a
//! version is written once and never changed, so that a run can point at exactly what it ran. There is
//! no schedule here: reports are run when someone asks.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("analytics_report_definitions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("public_id").length(36);
            table.string("name").length(120);
            table.string("owner_sub");
            table.string("visibility").length(10).default("private");
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.unique("public_id");
            table.index(["tenant_id", "owner_sub"]);
        })
        .await?;
    tx.schema()
        .create("analytics_report_versions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("definition_id");
            table.integer("version");
            table.string("dataset").length(64);
            table.json("fields").default("[]");
            table.json("filters").default("[]");
            table.json("group_by").default("[]");
            table.json("aggregates").default("[]");
            table.json("order_by").default("[]");
            table.integer("retain_days").nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["definition_id", "version"]);
            table.index(["tenant_id", "definition_id"]);
        })
        .await
}
