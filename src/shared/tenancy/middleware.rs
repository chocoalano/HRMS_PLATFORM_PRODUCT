use laravel::auth::Auth;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;
use sso_sas::{Account, Identity, Sso};

use crate::shared::auth::User;
use crate::shared::auth::bearer::{self, Refusal};
use crate::shared::auth::inertia::share_workspace;
use crate::shared::errors::api_error;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::workspace::{ByToken, Workspace};

/// Works out the tenant for a request of a signed-in person, from what the platform allows right
/// now. Someone with no tenant to work in is sent to choose one (or told they have none).
#[middleware]
pub async fn resolve_workspace(
    sso: Sso,
    auth: Auth<User>,
    session: Session,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;

    let Some(mut workspace) = Workspace::open(user, &sso, &session).await? else {
        return Ok(Redirect::to("/workspaces").status(303).into_response());
    };
    let tenant = workspace.tenant.clone();

    // Everything after this works in the tenant's database.
    tenancy::run(&tenant, async move || {
        workspace.visit().await?;
        let seen = limits(&mut workspace).await?;
        request.extensions_mut().insert(workspace.clone());
        share_workspace(&sso, &workspace)?;

        Ok(branch_access::within(seen, next.run(request)).await)
    })
    .await
}

/// Works out who calls, and in which tenant, from the access token alone: nothing else a caller
/// sends can choose the tenant. For other systems, on API routes, which have no session.
#[middleware]
pub async fn resolve_bearer_workspace(request: Request, next: Next) -> laravel::Result<Response> {
    let Some(token) = request.bearer_token().map(str::to_owned) else {
        return Ok(unauthenticated());
    };
    let identity = match bearer::identify(&token).await {
        Ok(identity) => identity,
        Err(Refusal::Unauthenticated) => return Ok(unauthenticated()),
        Err(Refusal::Unavailable) => {
            return Ok(api_error(
                503,
                "platform_unavailable",
                "Platform SSO belum bisa dihubungi. Coba lagi.",
            ));
        }
    };

    match serve(identity, request, next).await {
        Err(error) if error.status().as_u16() == 503 && tenancy::is_busy(&error) => {
            Ok(api_error(503, "tenant_busy", tenancy::BUSY))
        }
        Err(error) if error.status().as_u16() == 503 => Ok(api_error(
            503,
            "tenant_not_ready",
            "Organisasi sedang disiapkan. Coba lagi sebentar.",
        )),
        answer => answer,
    }
}

async fn serve(identity: Identity, mut request: Request, next: Next) -> laravel::Result<Response> {
    // Which of several tenants is meant is not the API's to guess, nor the caller's to say.
    let platform_tenant = match identity.tenants.as_slice() {
        [only] => only,
        [] => {
            return Ok(api_error(
                403,
                "no_tenant",
                &format!(
                    "Akun ini tidak punya organisasi yang membuka {}.",
                    laravel::config().app.name
                ),
            ));
        }
        _ => {
            return Ok(api_error(
                409,
                "multiple_tenants",
                "Token ini milik lebih dari satu organisasi.",
            ));
        }
    };
    // A known account is read, not written: it is brought up to date when it signs in.
    let user = match User::first_where(User::sub.eq(identity.sub.as_str())).await? {
        Some(user) => user,
        None => <User as Account>::sync(&identity).await?,
    };
    if user.suspended || user.deleted_at.is_some() {
        return Ok(api_error(
            403,
            "forbidden",
            &format!("Akun ini tidak boleh membuka {}.", laravel::config().app.name),
        ));
    }

    let mut workspace = Workspace::enter(user, platform_tenant).await?;
    let tenant = workspace.tenant.clone();

    tenancy::run(&tenant, async move || {
        workspace.visit().await?;
        let seen = limits(&mut workspace).await?;
        request.extensions_mut().insert(workspace.clone());
        request.extensions_mut().insert(ByToken);

        Ok(branch_access::within(seen, next.run(request)).await)
    })
    .await
}

/// Who the person may see here. A platform administrator is never limited, or nobody could lift a
/// limit again.
async fn limits(workspace: &mut Workspace) -> laravel::Result<branch_access::Seen> {
    if workspace.is_admin {
        return Ok(None);
    }
    let seen = branch_access::seen_by(workspace.scope(), workspace.user.id).await?;
    workspace.restricted = seen.is_some();

    Ok(seen)
}

fn unauthenticated() -> Response {
    api_error(401, "unauthenticated", "Token akses tidak ada atau tidak berlaku.")
}
