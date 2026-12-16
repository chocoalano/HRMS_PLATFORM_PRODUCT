//! Gives the HR manager role a tenant already has `statutory.manage`: the rates of BPJS and PPh 21,
//! and who is left out of which contribution. HR officers do not get it.
//!
//! A tenant with no roles yet is left alone: it is given everything when its roles are made.

use laravel::db::AnyTransaction;

const GRANTS: [(&str, &[&str]); 1] = [("hr_manager", &["statutory.manage"])];

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for (role, permissions) in GRANTS {
        for &permission in permissions {
            tx.query(
                "INSERT INTO permissions (name, guard_name, created_at, updated_at) \
                 SELECT $1, 'web', now(), now() WHERE EXISTS (SELECT 1 FROM roles WHERE name = $2) \
                 ON CONFLICT (name, guard_name) DO NOTHING",
            )
            .bind(permission)
            .bind(role)
            .statement()
            .await?;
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
