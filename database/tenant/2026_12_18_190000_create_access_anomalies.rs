//! What the watch over access found, and the numbers a tenant may move to make it stricter or looser.
//!
//! A finding is one rule, one person and one window, once: the unique index is what keeps a scan that is
//! made again from keeping it twice. Nothing in it is a value of the data that was looked at, only the
//! ids of the rows of the trail that were the evidence. The three thresholds are columns of the settings
//! row, empty where the tenant never set one, so that the code's numbers stand.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("analytics_anomaly_findings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("public_id").length(36);
            table.string("rule").length(24);
            table.string("actor_sub");
            table.timestamp("window_start");
            table.timestamp("window_end");
            table.integer("count").default(0);
            table.string("severity").length(8);
            table.json("evidence").default("[]");
            table.string("status").length(12).default("open");
            table.string("handled_by_sub").nullable();
            table.timestamp("handled_at").nullable();
            table.string("note").length(500).nullable();
            table.timestamps();

            table.unique(["tenant_id", "rule", "actor_sub", "window_start"]);
            table.unique(["public_id"]);
            table.index(["tenant_id", "status", "window_start"]);
        })
        .await?;
    tx.schema()
        .alter("analytics_settings", |table| {
            table.integer("anomaly_burst_accesses").nullable();
            table.integer("anomaly_distinct_employees").nullable();
            table.integer("anomaly_refusals").nullable();
        })
        .await
}
