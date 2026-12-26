//! The rest of what a tenant may set about watching access: the minutes a burst is counted within, and
//! the working day an export is judged by. All four are columns of the settings row, empty where the
//! tenant never set one, so that the code's numbers stand (ten minutes, seven to nineteen, and the
//! weekend a day of rest).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("analytics_settings", |table| {
            table.integer("anomaly_burst_minutes").nullable();
            table.integer("export_hours_from").nullable();
            table.integer("export_hours_until").nullable();
            table.boolean("export_weekend_rest").nullable();
        })
        .await
}
