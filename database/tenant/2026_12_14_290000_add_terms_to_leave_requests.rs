//! The terms of a leave request as they stood when it was asked: whether its days are paid and
//! whether they come from a balance. A later change of the type does not rewrite them. Requests made
//! before this take the terms their type has now.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("leave_requests", |table| {
            table.boolean("paid").default(true);
            table.boolean("has_balance").default(false);
        })
        .await?;
    tx.query(
        "UPDATE leave_requests SET paid = leave_types.paid, has_balance = leave_types.has_balance
         FROM leave_types WHERE leave_types.id = leave_requests.leave_type_id",
    )
    .statement()
    .await?;

    Ok(())
}
