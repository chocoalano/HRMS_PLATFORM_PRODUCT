//! Lets a requisition take back the seat of someone who did not start after all: the conversion says
//! it has been given back, so it is given once, and the requisition says whether it was held when
//! its last seat was taken, so it goes back to where it stood.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("ats_conversions", |table| {
            table.timestamp("seat_returned_at").nullable();
        })
        .await?;
    tx.schema()
        .alter("ats_requisitions", |table| {
            table.boolean("filled_while_held").default(false);
        })
        .await?;

    Ok(())
}
