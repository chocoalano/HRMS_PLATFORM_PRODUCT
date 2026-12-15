//! Leave is counted in half days: what was held in days is doubled, a request may be for one half of
//! a day, and a type says whether it may.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("leave_types", |table| {
            table.boolean("half_day").default(false);
        })
        .await?;
    tx.schema()
        .alter("leave_requests", |table| {
            table.rename_column("days", "half_days");
            table.string("portion").length(16).nullable();
        })
        .await?;
    tx.schema()
        .alter("leave_ledgers", |table| {
            table.rename_column("days", "half_days");
        })
        .await?;
    tx.query("UPDATE leave_requests SET half_days = half_days * 2")
        .statement()
        .await?;
    tx.query("UPDATE leave_ledgers SET half_days = half_days * 2")
        .statement()
        .await?;

    Ok(())
}
