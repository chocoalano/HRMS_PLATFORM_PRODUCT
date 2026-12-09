use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_events", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.foreign_id("actor_user_id").nullable().references("users").null_on_delete();
            table.string("action");
            table.string("subject").nullable();
            table.json("meta").default("{}");
            table.timestamp("created_at").use_current();

            table.index(["tenant_id", "created_at"]);
        })
        .await
}
