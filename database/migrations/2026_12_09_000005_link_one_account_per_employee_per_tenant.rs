use laravel::db::AnyTransaction;

/// An account is linked to at most one employee of a tenant (rows without an account never clash,
/// on SQLite and on PostgreSQL alike), and finding the employees that share an email is by tenant.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("employees", |table| {
            table.unique(["tenant_id", "user_id"]);
            table.index(["tenant_id", "email"]);
        })
        .await
}
