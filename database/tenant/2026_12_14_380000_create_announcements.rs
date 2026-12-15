//! News from the company and who opened each version of it, and the permission to write them for the
//! HR roles a tenant already has.

use laravel::db::AnyTransaction;

const ROLES: [&str; 2] = ["hr_officer", "hr_manager"];

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("announcements", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("title").length(150);
            table.text("body");
            table.string("audience").length(12);
            table.big_integer("branch_id").nullable();
            table.string("department").length(100).nullable();
            table.integer("version");
            table.timestamp("published_at").nullable();
            table.timestamp("withdrawn_at").nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.index(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("announcement_reads", |table| {
            table.id();
            table.big_integer("tenant_id");
            table
                .foreign_id("announcement_id")
                .references("announcements")
                .cascade_on_delete();
            table.big_integer("employee_id");
            table.integer("version");
            table.timestamp("read_at");
            table.timestamps();

            table.unique(["tenant_id", "announcement_id", "employee_id", "version"]);
        })
        .await?;

    for role in ROLES {
        tx.query(
            "INSERT INTO permissions (name, guard_name, created_at, updated_at) \
             SELECT 'announcements.manage', 'web', now(), now() \
             WHERE EXISTS (SELECT 1 FROM roles WHERE name = $1) \
             ON CONFLICT (name, guard_name) DO NOTHING",
        )
        .bind(role)
        .statement()
        .await?;
        tx.query(
            "INSERT INTO role_has_permissions (role_id, permission_id) \
             SELECT roles.id, permissions.id FROM roles, permissions \
             WHERE roles.name = $1 AND roles.guard_name = 'web' \
             AND permissions.name = 'announcements.manage' AND permissions.guard_name = 'web' \
             ON CONFLICT DO NOTHING",
        )
        .bind(role)
        .statement()
        .await?;
    }

    Ok(())
}
