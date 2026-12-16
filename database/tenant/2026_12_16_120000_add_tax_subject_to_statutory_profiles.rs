//! What decides which tax a person's pay is under, and how: a gross up of the tax the company
//! pays, whether the person is a foreign national, whether they are a domestic or a foreign
//! taxpayer, and the days a foreigner becomes or ceases to be a domestic taxpayer in a year. All
//! of it is off for everyone until it is set: a person keeps being taxed as they were.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("statutory_profiles", |table| {
            table.boolean("gross_up").default(false);
            table.boolean("foreign_national").default(false);
            table.string("tax_residency").length(10).default("domestic");
            table.date("domestic_from").nullable();
            table.date("domestic_until").nullable();
        })
        .await?;

    Ok(())
}
