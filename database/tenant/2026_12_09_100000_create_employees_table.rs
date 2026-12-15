//! A tenant database's `hrms` schema. `tenant_id`, `user_id` and `actor_user_id` point at rows of
//! the central database, so they carry no foreign key; `tenant_id` stays as a second lock beside the
//! database itself.
//!
//! The platform compiles this folder to run it, so a migration here uses only the framework and
//! `spatie_permission`.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employees", |table| {
            table.id();
            table.big_integer("tenant_id");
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
            table.big_integer("user_id").nullable();
            table.soft_deletes();
            table.timestamps();

            // Includes soft-deleted rows, so a number is never reused.
            table.unique(["tenant_id", "employee_number"]);
            table.unique(["tenant_id", "user_id"]);
            table.index(["tenant_id", "status"]);
            table.index(["tenant_id", "department"]);
            table.index(["tenant_id", "email"]);
            table.index("user_id");
        })
        .await
}
