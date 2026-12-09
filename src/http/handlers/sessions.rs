use laravel::auth::Auth;
use laravel::http::{IntoResponse, Redirect, Response};
use laravel::inertia::{self, Page, props};

use crate::models::User;

/// People sign in at the SSO platform, so the login page only sends them there.
#[laravel::auth::page(login)]
pub async fn login() -> Redirect {
    Redirect::to("/auth/sso-sas/redirect")
}

pub async fn welcome(auth: Auth<User>) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(Redirect::to("/dashboard").into_response());
    }

    Ok(inertia::render("Welcome", props! {}).into_response())
}

pub async fn dashboard() -> Page {
    inertia::render("Dashboard", props! {})
}
