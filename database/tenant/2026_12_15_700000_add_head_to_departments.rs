//! Who heads a department: the employee a rule may ask after the managers.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("departments", |table| {
            table.big_integer("head_employee_id").nullable();
        })
        .await
}
