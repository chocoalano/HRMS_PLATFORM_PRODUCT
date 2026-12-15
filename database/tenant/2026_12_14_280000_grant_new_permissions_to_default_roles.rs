//! Gives the HR roles a tenant already has the permissions added since they were made. Roles are
//! otherwise only completed when somebody new first reaches the tenant.
//!
//! A tenant with no roles yet is left alone: it is given everything when its roles are made.

use laravel::db::AnyTransaction;

const GRANTS: [(&str, &[&str]); 2] = [
    (
        "hr_officer",
        &[
            "attendance.view",
            "attendance.manage",
            "leave.manage",
            "overtime.manage",
        ],
    ),
    (
        "hr_manager",
        &[
            "attendance.view",
            "attendance.manage",
            "attendance.approve",
            "leave.manage",
            "overtime.manage",
            "payroll.manage",
        ],
    ),
];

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
