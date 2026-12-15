//! How days arrive and leave a balance by the calendar: the terms of a type, and for every movement
//! the day it counts from and, when the calendar made it, the period it is for.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("leave_types", |table| {
            table.string("accrual").length(8).default("manual");
            table.date("accrues_from").nullable();
            table.integer("carry_max").nullable();
            table.integer("carry_expiry_month").nullable();
            table.date("carry_since").nullable();
        })
        .await?;
    tx.schema()
        .alter("leave_ledgers", |table| {
            table.date("effective_on").nullable();
            table.string("period").length(24).nullable();
            table.unique(["tenant_id", "employee_id", "leave_type_id", "period"]);
        })
        .await?;
    tx.query("UPDATE leave_ledgers SET effective_on = created_at::date")
        .statement()
        .await?;
    tx.query("ALTER TABLE leave_ledgers ALTER COLUMN effective_on SET NOT NULL")
        .statement()
        .await?;

    Ok(())
}
