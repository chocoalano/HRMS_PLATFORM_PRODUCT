//! Flat interest on cash advances. The policy holds the yearly rate in basis points and the most it
//! may be set to; an advance keeps the rate it was paid out at, and each installment its share of
//! the principal and of the interest.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("cash_advance_policies", |table| {
            table.integer("interest_bps_per_year").default(0);
            table.integer("max_interest_bps").default(2400);
        })
        .await?;
    tx.schema()
        .alter("cash_advances", |table| {
            table.integer("interest_bps").default(0);
            table.big_integer("interest_total").default(0);
        })
        .await?;
    tx.schema()
        .alter("cash_advance_installments", |table| {
            table.big_integer("principal_part").default(0);
            table.big_integer("interest_part").default(0);
        })
        .await?;

    // Without interest, an installment is all principal.
    tx.query("UPDATE cash_advance_installments SET principal_part = amount")
        .statement()
        .await?;

    Ok(())
}
