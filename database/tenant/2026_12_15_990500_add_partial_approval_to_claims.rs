//! A claim may be agreed to for less than was asked. `approved_amount` is what is agreed to, with
//! the approver's reason; an approval request says the most an answer may agree to.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("approval_requests", |table| {
            table.big_integer("adjustable_amount").nullable();
        })
        .await?;
    tx.schema()
        .alter("reimbursement_claims", |table| {
            table.big_integer("approved_amount").nullable();
            table.string("approval_note").length(300).nullable();
        })
        .await?;

    // What was agreed to before this was in full, and stays what it was.
    tx.query(
        "UPDATE reimbursement_claims SET approved_amount = amount WHERE status IN ('approved', 'paid') \
         AND approved_amount IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
