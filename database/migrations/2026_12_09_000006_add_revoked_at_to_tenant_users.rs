use laravel::db::AnyTransaction;

/// `tenant_users` says who has been in a tenant, so a person the platform later lets out has to be
/// marked, not removed: `revoked_at` is set while the platform no longer lists the tenant for them.
///
/// Employees deleted before the unique index on `(tenant_id, user_id)` may still hold the account
/// they had; a deleted record must not keep an account away from a live one.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenant_users", |table| {
            table.timestamp("revoked_at").nullable();
        })
        .await?;

    tx.query("UPDATE employees SET user_id = NULL WHERE deleted_at IS NOT NULL AND user_id IS NOT NULL")
        .statement()
        .await?;

    Ok(())
}
