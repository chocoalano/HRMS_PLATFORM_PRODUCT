//! Whether an employment change touches pay, and the paper it rests on. Amounts are payroll's.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employment_changes", |table| {
            table.boolean("affects_salary").default(false);
            table.big_integer("document_id").nullable();
        })
        .await
}
