//! The account a revocation names. A deleted record lets go of its account, so without this a
//! revocation that failed could not be tried again by account.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employee_access", |table| {
            table.string("sub").nullable();
        })
        .await
}
