//! Gives the HR manager role a tenant already has the performance permission.
//!
//! A tenant with no roles yet is left alone: it is given everything when its roles are made.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "INSERT INTO permissions (name, guard_name, created_at, updated_at) \
         SELECT 'performance.manage', 'web', now(), now() \
         WHERE EXISTS (SELECT 1 FROM roles WHERE name = 'hr_manager') \
         ON CONFLICT (name, guard_name) DO NOTHING",
    )
    .statement()
    .await?;
    tx.query(
        "INSERT INTO role_has_permissions (role_id, permission_id) \
         SELECT roles.id, permissions.id FROM roles, permissions \
         WHERE roles.name = 'hr_manager' AND roles.guard_name = 'web' \
         AND permissions.name = 'performance.manage' AND permissions.guard_name = 'web' \
         ON CONFLICT DO NOTHING",
    )
    .statement()
    .await?;

    Ok(())
}
