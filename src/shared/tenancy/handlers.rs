//! Choosing the organization to work in, and saying which one that is.

pub mod workspaces {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use sso_sas::Sso;

    use crate::shared::tenancy::workspace::{SESSION_KEY, TenantChoice};

    #[laravel::input]
    #[validate(authenticated)]
    pub struct ChooseWorkspace {
        #[validate(required)]
        tenant: String,
    }

    /// The tenants the platform lets this person into, to choose from. It is empty for someone who has
    /// none, and the page then explains that.
    pub async fn index(sso: Sso) -> Page {
        let tenants: Vec<TenantChoice> = sso.tenants().iter().map(TenantChoice::from).collect();

        inertia::render("Workspaces", props! { tenants => tenants })
    }

    pub async fn store(sso: Sso, session: Session, Valid(form): Valid<ChooseWorkspace>) -> laravel::Result<Redirect> {
        laravel::abort_unless(sso.is_member(&form.tenant), 403)?;
        session.put(SESSION_KEY, &form.tenant);

        Ok(Redirect::to("/dashboard"))
    }
}

pub mod contexts {
    use laravel::prelude::*;
    use serde_json::json;

    use crate::shared::auth::access;
    use crate::shared::tenancy::workspace::Workspace;
    use crate::shared::tenancy::zone;

    /// Who the caller is here and what they may do. The platform tells applications nothing about
    /// companies or branches yet, so none are named.
    pub async fn show(workspace: Workspace) -> laravel::Result<Response> {
        let mut permissions = Vec::new();
        for permission in access::permission::ALL {
            if workspace.can(permission).await? {
                permissions.push(permission);
            }
        }

        Ok(Json(json!({
            "sub": workspace.user.sub,
            "tenant": {
                "public_id": workspace.tenant.sso_tenant_id,
                "name": workspace.tenant.name,
                "time_zone": zone::zone().name(),
            },
            "app_role": if workspace.is_admin { "admin" } else { "user" },
            "permissions": permissions,
        }))
        .into_response()
        .with_header("cache-control", "no-store"))
    }
}
