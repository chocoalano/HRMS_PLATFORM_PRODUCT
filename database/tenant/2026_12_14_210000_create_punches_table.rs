//! Every clock-in and clock-out as it arrived. A punch is never rewritten; only its review is added.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("punches", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("direction").length(5);
            table.string("source").length(10);
            table.timestamp("received_at");
            table.timestamp("device_at").nullable();
            table.date("work_date");
            table.big_integer("roster_entry_id").nullable();
            table.big_integer("site_id");
            table.double("latitude");
            table.double("longitude");
            table.double("accuracy_m").nullable();
            table.integer("distance_m");
            table.boolean("outside");
            table.boolean("unscheduled");
            table.boolean("low_accuracy");
            table.boolean("mocked");
            table.string("reason").length(300).nullable();
            table.string("review").length(10);
            table.string("reviewed_by_sub").nullable();
            table.timestamp("reviewed_at").nullable();
            table.string("review_note").length(300).nullable();
            table.string("selfie_path").nullable();
            table.timestamp("selfie_purged_at").nullable();
            table.string("client_key").length(64);
            table.timestamps();

            table.unique(["tenant_id", "employee_id", "client_key"]);
            table.index(["tenant_id", "work_date"]);
            table.index(["tenant_id", "review"]);
        })
        .await
}
