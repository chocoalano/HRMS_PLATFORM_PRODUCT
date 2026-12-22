//! Gives the roles a tenant already has the analytics permissions: HR managers `analytics.view`,
//! `analytics.manage` and `analytics.export`, HR officers `analytics.view`. The two `audit.*`
//! permissions are made but given to no role: reading the trail is a grant made by hand.
//!
//! A tenant with no roles yet is left alone: it is given everything when its roles are made.

use laravel::db::AnyTransaction;

const PERMISSIONS: [&str; 5] = [
    "analytics.view",
    "analytics.manage",
    "analytics.export",
    "audit.view",
    "audit.manage",
];

const GRANTS: [(&str, &[&str]); 2] = [
    (
        "hr_manager",
        &["analytics.view", "analytics.manage", "analytics.export"],
    ),
    ("hr_officer", &["analytics.view"]),
];

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for permission in PERMISSIONS {
        tx.query(
            "INSERT INTO permissions (name, guard_name, created_at, updated_at) \
             SELECT $1, 'web', now(), now() WHERE EXISTS (SELECT 1 FROM roles) \
             ON CONFLICT (name, guard_name) DO NOTHING",
        )
        .bind(permission)
        .statement()
        .await?;
    }
    for (role, permissions) in GRANTS {
        for &permission in permissions {
            tx.query(
                "INSERT INTO role_has_permissions (role_id, permission_id) \
                 SELECT roles.id, permissions.id FROM roles, permissions \
                 WHERE roles.name = $1 AND roles.guard_name = 'web' \
                 AND permissions.name = $2 AND permissions.guard_name = 'web' \
                 ON CONFLICT DO NOTHING",
            )
            .bind(role)
            .bind(permission)
            .statement()
            .await?;
        }
    }

    Ok(())
}
