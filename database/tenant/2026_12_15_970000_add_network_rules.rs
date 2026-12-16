//! Which networks people may clock in from, and which one each punch came from.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attendance_network_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.text("allowed_networks").nullable();
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .alter("attendance_sites", |table| {
            table.text("allowed_networks").nullable();
            table.jsonb("wifi_networks").nullable();
            table.string("network_rule").length(10).default("review");
        })
        .await?;
    tx.schema()
        .alter("punches", |table| {
            table.string("ip").length(45).nullable();
            table.string("wifi_ssid").length(64).nullable();
            table.string("wifi_bssid").length(17).nullable();
            table.boolean("on_network").nullable();
        })
        .await
}
