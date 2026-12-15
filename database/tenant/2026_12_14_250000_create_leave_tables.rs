//! The kinds of leave a tenant gives, what was asked, and every movement of a balance.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("leave_types", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(100);
            table.boolean("paid");
            table.boolean("has_balance");
            table.integer("max_days").nullable();
            table.integer("default_days");
            table.integer("min_service_months");
            table.boolean("needs_attachment");
            table.string("employment_types").length(100);
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.index(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("leave_requests", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.foreign_id("leave_type_id").references("leave_types");
            table.date("starts_on");
            table.date("ends_on");
            table.integer("days");
            table.string("reason").length(500);
            table.string("attachment_name").nullable();
            table.string("attachment_path").nullable();
            table.string("status").length(10);
            table.string("requested_by_sub");
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
            table.index(["tenant_id", "status"]);
        })
        .await?;
    tx.schema()
        .create("leave_ledgers", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.foreign_id("leave_type_id").references("leave_types");
            table.string("kind").length(10);
            table.integer("days");
            table.big_integer("request_id").nullable();
            table.string("note").length(300).nullable();
            table.string("recorded_by_sub");
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
        })
        .await
}
