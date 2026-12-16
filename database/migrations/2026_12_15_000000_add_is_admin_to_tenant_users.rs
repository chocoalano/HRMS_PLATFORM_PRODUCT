use laravel::db::AnyTransaction;

/// The platform says who administers HRMS in a tenant only while they are being served. Notices
/// that only an administrator can act on are written when nobody is asking, so it is noted here.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenant_users", |table| {
            table.boolean("is_admin").default(false);
        })
        .await
}
