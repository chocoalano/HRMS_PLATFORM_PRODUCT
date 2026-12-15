//! Email as a second channel: one delivery for each notice and channel, what each person and the
//! company chose, and the permission to keep that for the HR roles a tenant already has.

use laravel::db::AnyTransaction;

const ROLES: [&str; 2] = ["hr_officer", "hr_manager"];

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notification_deliveries", |table| {
            table.id();
            table.big_integer("tenant_id");
            table
                .foreign_id("notification_id")
                .references("notifications")
                .cascade_on_delete();
            table.string("channel").length(10);
            table.string("status").length(10);
            table.integer("attempts").default(0);
            table.timestamp("next_attempt_at").nullable();
            table.string("last_error").nullable();
            table.timestamp("sent_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "notification_id", "channel"]);
            table.index(["tenant_id", "status"]);
        })
        .await?;
    tx.schema()
        .create("notification_preferences", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("user_sub");
            table.boolean("email");
            table.timestamps();

            table.unique(["tenant_id", "user_sub"]);
        })
        .await?;
    tx.schema()
        .create("notification_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.text("email_kinds");
            table.string("closing").length(500).nullable();
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;

    for role in ROLES {
        tx.query(
            "INSERT INTO permissions (name, guard_name, created_at, updated_at) \
             SELECT 'notifications.manage', 'web', now(), now() \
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
             AND permissions.name = 'notifications.manage' AND permissions.guard_name = 'web' \
             ON CONFLICT DO NOTHING",
        )
        .bind(role)
        .statement()
        .await?;
    }

    Ok(())
}
