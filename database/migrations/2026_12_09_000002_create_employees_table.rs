use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employees", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.string("employee_number");
            table.string("full_name");
            table.string("email").nullable();
            table.string("phone").nullable();
            table.date("birth_date").nullable();
            table.string("gender").nullable();
            table.string("department").nullable();
            table.string("position").nullable();
            table.date("hire_date").nullable();
            table.string("status").default("active");
            table.text("address").nullable();
            table.foreign_id("user_id").nullable().references("users").null_on_delete();
            table.timestamp("deleted_at").nullable();
            table.timestamps();

            // Includes soft-deleted rows, so a number is never reused.
            table.unique(["tenant_id", "employee_number"]);
            table.index(["tenant_id", "status"]);
            table.index(["tenant_id", "department"]);
            table.index("user_id");
        })
        .await
}
