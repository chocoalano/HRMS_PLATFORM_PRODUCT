//! Payroll periods: their state, the snapshots of what they pay, what left for finance, and what
//! could not be reconciled. Snapshot lines are never changed once a period is locked, so they keep
//! the person's name and number rather than a key that deleting the person would take with it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("payroll_cutoffs", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("period").length(7);
            table.integer("version");
            table.string("state").length(12);
            table.date("from_date");
            table.date("to_date");
            table.string("prepared_by_sub").nullable();
            table.timestamp("prepared_at").nullable();
            table.string("locked_by_sub").nullable();
            table.timestamp("locked_at").nullable();
            table.string("reopen_reason").length(500).nullable();
            table.string("reopened_by_sub").nullable();
            table.timestamps();

            table.unique(["tenant_id", "period"]);
        })
        .await?;
    tx.schema()
        .create("payroll_snapshots", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cutoff_id");
            table.integer("version");
            table.string("state").length(12);
            table.string("rule_version").length(40);
            table.big_integer("total");
            table.timestamps();

            table.unique(["tenant_id", "cutoff_id", "version"]);
        })
        .await?;
    tx.schema()
        .create("payroll_snapshot_lines", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("snapshot_id");
            table.big_integer("employee_id");
            table.string("employee_number").length(50);
            table.string("employee_name").length(150);
            table.string("component").length(24);
            table.big_integer("amount");
            table.string("source_type").length(32);
            table.big_integer("source_id").nullable();
            table.boolean("taxable").default(false);
            table.string("detail").length(200);
            table.timestamps();

            table.index(["tenant_id", "snapshot_id"]);
            table.index(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("payroll_exports", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cutoff_id");
            table.integer("version");
            table.string("idempotency_key").length(160);
            table.string("contract").length(40);
            table.string("checksum").length(64);
            table.jsonb("payload");
            table.string("created_by_sub");
            table.string("acknowledged_ref").length(100).nullable();
            table.big_integer("acknowledged_total").nullable();
            table.string("acknowledged_by_sub").nullable();
            table.timestamp("acknowledged_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "idempotency_key"]);
            table.index(["tenant_id", "cutoff_id"]);
        })
        .await?;
    tx.schema()
        .create("payroll_exceptions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cutoff_id");
            table.string("kind").length(24);
            table.big_integer("subject_id").nullable();
            table.big_integer("employee_id").nullable();
            table.big_integer("amount");
            table.string("status").length(10);
            table.string("note").length(500).nullable();
            table.string("resolved_by_sub").nullable();
            table.timestamp("resolved_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "cutoff_id", "status"]);
        })
        .await?;
    tx.schema()
        .create("payroll_slip_views", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("snapshot_id");
            table.big_integer("employee_id");
            table.timestamp("viewed_at");
            table.timestamps();

            table.index(["tenant_id", "snapshot_id", "employee_id"]);
        })
        .await
}
