//! How long a turn may take and what happens after. A request keeps the terms of the rule as it
//! stood when it was asked, so a later change of the rule does not move what already waits.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("approval_rules", |table| {
            table.integer("hours").nullable();
            table.string("on_overdue").length(10).default("escalate");
            table.integer("version").default(1);
        })
        .await?;
    tx.schema()
        .alter("approval_requests", |table| {
            table.integer("rule_version").default(0);
            table.integer("hours").nullable();
            table.string("on_overdue").length(10).default("escalate");
        })
        .await?;
    tx.schema()
        .alter("approval_steps", |table| {
            table.timestamp("due_at").nullable();
            table.timestamp("reminded_at").nullable();
            table.timestamp("overdue_at").nullable();
        })
        .await
}
