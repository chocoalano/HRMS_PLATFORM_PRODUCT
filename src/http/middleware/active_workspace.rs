use laravel::auth::Auth;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;
use sso_sas::Sso;

use crate::http::middleware::share_workspace;
use crate::http::workspace::Workspace;
use crate::models::User;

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

    let Some(workspace) = Workspace::open(user, &sso, &session).await? else {
        return Ok(Redirect::to("/workspaces").status(303).into_response());
    };
    share_workspace(&sso, &workspace)?;
    request.extensions_mut().insert(workspace);

    Ok(next.run(request).await)
}
