//! Where a tenant's events are sent besides the platform's own webhook, and what became of each
//! sending. A secret is kept sealed with the application's key, or only the name of the variable
//! that holds it. A delivery keeps the body it was made with, so that sending it again changes
//! nothing. The outbox records when an event was passed on to the subscriptions, apart from when it
//! reached the platform's webhook.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("integration_subscriptions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(120);
            table.string("url").length(500);
            table.json("patterns");
            table.string("secret_kind").length(6);
            table.text("sealed_secret").nullable();
            table.string("env_name").length(100).nullable();
            table.string("previous_kind").length(6).nullable();
            table.text("previous_secret").nullable();
            table.string("previous_env_name").length(100).nullable();
            table.timestamp("rotated_at").nullable();
            table.boolean("active").default(true);
            table.integer("failures").default(0);
            table.big_integer("receives_after").default(0);
            table.string("created_by_sub");
            table.timestamps();

            table.index(["tenant_id", "active"]);
        })
        .await?;
    tx.schema()
        .create("webhook_deliveries", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("subscription_id");
            table.string("event_id").length(36);
            table.string("event_name").length(120);
            table.text("body");
            table.string("correlation_id").length(64).nullable();
            table.string("status").length(10);
            table.integer("attempts").default(0);
            table.integer("resends").default(0);
            table.timestamp("next_attempt_at").nullable();
            table.timestamp("last_attempt_at").nullable();
            table.integer("last_status").nullable();
            table.string("last_error").length(200).nullable();
            table.integer("last_latency_ms").nullable();
            table.timestamp("accepted_at").nullable();
            table.timestamp("failed_at").nullable();
            table.timestamps();

            table.unique(["subscription_id", "event_id"]);
            table.index(["tenant_id", "subscription_id", "status", "next_attempt_at"]);
        })
        .await?;
    tx.schema()
        .alter("outbox_events", |table| {
            table.timestamp("fanned_out_at").nullable();
        })
        .await?;
    tx.query("CREATE INDEX outbox_events_not_fanned_out_index ON outbox_events (tenant_id, id) WHERE fanned_out_at IS NULL")
        .statement()
        .await?;

    Ok(())
}
