use laravel::db::AnyTransaction;

/// The unique key leads with `tenant_id`, so finding a person's tenants needs an index of its own.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenant_users", |table| {
            table.index("user_id");
        })
        .await
}
