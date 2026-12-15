//! The account HR took off a record by hand, so that signing in with the same email does not put it
//! back. It names a central account, so it carries no foreign key.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employees", |table| {
            table.big_integer("unlinked_user_id").nullable();
        })
        .await
}
