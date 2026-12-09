use laravel::http::Redirect;

/// People sign in at the SSO platform, so the login page only sends them there.
#[laravel::auth::page(login)]
pub async fn login() -> Redirect {
    Redirect::to("/auth/sso-sas/redirect")
}
