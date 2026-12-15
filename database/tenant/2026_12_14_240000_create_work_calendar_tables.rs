//! The official holidays a tenant keeps, and whether it works five or six days a week.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("holidays", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.date("day");
            table.string("name").length(100);
            table.timestamps();

            table.unique(["tenant_id", "day"]);
        })
        .await?;
    tx.schema()
        .create("work_calendar_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.integer("week_days");
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await
}
