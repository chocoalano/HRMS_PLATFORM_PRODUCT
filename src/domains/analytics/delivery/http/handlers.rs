//! One module per resource.

pub mod dashboards {
    use laravel::inertia::{self, Page, props};

    use crate::domains::analytics::application::services::get_started;
    use crate::domains::analytics::domain::policies::Rights;
    use crate::domains::employees::{browse_employees, ports};
    use crate::domains::{attendance, organization};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        // Someone who may not see employees gets no figures about them.
        let counts = if workspace.can(permission::EMPLOYEES_VIEW).await? {
            Some(browse_employees::status_counts(&ports(), workspace.scope()).await?)
        } else {
            None
        };

        let rights = Rights {
            manage_permissions: workspace.can(permission::PERMISSIONS_MANAGE).await?,
            add_employees: workspace.can(permission::EMPLOYEES_CREATE).await?,
            change_records: workspace.can(permission::EMPLOYEES_UPDATE).await?,
            manage_attendance: workspace.can(permission::ATTENDANCE_MANAGE).await?,
            own_record: workspace.can(permission::SELF_VIEW).await?,
        };
        let start = get_started::run(
            &ports(),
            &attendance::ports(),
            &organization::ports(),
            workspace.scope(),
            &workspace.user,
            rights,
        )
        .await?;

        Ok(inertia::render(
            "Dashboard",
            props! {
                tenant => props! {
                    name => workspace.tenant.name,
                    slug => workspace.tenant.slug,
                },
                counts => counts,
                start => start,
            },
        ))
    }
}
