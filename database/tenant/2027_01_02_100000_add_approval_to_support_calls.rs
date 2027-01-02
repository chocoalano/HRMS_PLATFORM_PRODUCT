//! Which agreement of a second person an order of the platform's support staff carried, and who gave
//! it. An agreement is taken once per tenant: the platform cannot be asked whether it exists, so the
//! book is where a second use of the same one is found. An order that needed none has neither.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("support_calls", |table| {
            table.big_integer("approval_id").nullable();
            table.string("approver_sub").length(100).nullable();
        })
        .await?;
    // The schema builder has no check and no partial index.
    tx.query(
        "ALTER TABLE support_calls ADD CONSTRAINT support_calls_approval_has_an_approver
            CHECK ((approval_id IS NULL) = (approver_sub IS NULL));
        CREATE UNIQUE INDEX support_calls_approval_unique ON support_calls (tenant_id, approval_id)
            WHERE approval_id IS NOT NULL;",
    )
    .unprepared()
    .await?;

    Ok(())
}
