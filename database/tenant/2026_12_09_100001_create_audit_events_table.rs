use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_events", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("actor_user_id").nullable();
            table.string("action");
            table.string("subject").nullable();
            table.json("meta").default("{}");
            table.timestamp("created_at").use_current();

            table.index(["tenant_id", "created_at"]);
        })
        .await
}
