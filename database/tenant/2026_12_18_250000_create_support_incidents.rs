//! The incidents that support keeps about the connections to other systems, and the targets of the
//! service level that a client has agreed to, which are empty until one has. An automatic incident
//! carries a key that is empty once it is resolved, so that a tenant has one of a kind at a time.
//! The accounting deliveries also keep how long their last try took, as the webhook deliveries do.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("support_incidents", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("kind").length(16);
            table.string("severity").length(2);
            table.string("title").length(200);
            table.string("reference_kind").length(16).nullable();
            table.string("reference").length(64).nullable();
            table.string("status").length(12).default("open");
            table.string("opened_by_sub").nullable();
            table.string("auto_key").length(24).nullable();
            table.timestamp("opened_at");
            table.timestamp("responded_at").nullable();
            table.string("responded_by_sub").nullable();
            table.timestamp("mitigated_at").nullable();
            table.string("mitigated_by_sub").nullable();
            table.string("mitigation").length(500).nullable();
            table.timestamp("resolved_at").nullable();
            table.string("resolved_by_sub").nullable();
            table.string("resolution").length(500).nullable();
            table.timestamps();

            table.index(["tenant_id", "status", "id"]);
            table.unique(["tenant_id", "auto_key"]);
        })
        .await?;
    tx.schema()
        .create("support_sla_targets", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("severity").length(2);
            table.integer("respond_minutes").nullable();
            table.integer("restore_minutes").nullable();
            table.timestamps();

            table.unique(["tenant_id", "severity"]);
        })
        .await?;
    tx.schema()
        .alter("accounting_deliveries", |table| {
            table.integer("last_latency_ms").nullable();
        })
        .await?;

    Ok(())
}
