use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenants", |table| {
            table.id();
            table.string("sso_tenant_id").unique();
            table.string("slug").nullable();
            table.string("name");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("sub").unique();
            table.string("name");
            table.string("email");
            table.boolean("email_verified").default(false);
            table.string("password").nullable();
            table.remember_token();
            table.boolean("suspended").default(false);
            table.timestamp("deleted_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("tenant_users", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.timestamp("last_seen_at").use_current();
            table.unique(["tenant_id", "user_id"]);
        })
        .await
}
