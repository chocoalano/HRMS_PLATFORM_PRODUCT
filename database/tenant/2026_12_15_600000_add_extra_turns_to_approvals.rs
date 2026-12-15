//! Turns a rule may ask for after the managers: the department head, HR and Finance. A turn's
//! `pool` says whose it is when the rule gave it to a group rather than to one person.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("approval_rules", |table| {
            table.boolean("department_head").default(false);
            table.boolean("hr").default(false);
            table.boolean("finance").default(false);
        })
        .await?;
    tx.schema()
        .alter("approval_steps", |table| {
            table.string("pool").length(10).nullable();
        })
        .await
}
