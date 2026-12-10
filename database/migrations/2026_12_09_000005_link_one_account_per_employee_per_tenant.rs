use laravel::db::AnyTransaction;

/// An account is linked to at most one employee of a tenant (rows without an account never clash,
/// on SQLite and on PostgreSQL alike), and finding the employees that share an email is by tenant.
///
/// A deleted employee may still hold the account it had, which would make the unique index fail
/// against the live record that holds it now, so deleted records let go of their accounts first.
/// Changing this migration after the fact is safe: the branch never shipped, and the runner keys
/// migrations by name, so a database that already ran it does not run it again (`000006` clears
/// the same rows there).
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("UPDATE employees SET user_id = NULL WHERE deleted_at IS NOT NULL AND user_id IS NOT NULL")
        .statement()
        .await?;

    tx.schema()
        .alter("employees", |table| {
            table.unique(["tenant_id", "user_id"]);
            table.index(["tenant_id", "email"]);
        })
        .await
}
