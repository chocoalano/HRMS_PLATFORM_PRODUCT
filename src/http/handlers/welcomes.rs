use laravel::auth::Auth;
use laravel::http::{IntoResponse, Redirect, Response};
use laravel::inertia::{self, props};

use crate::models::User;

pub async fn show(auth: Auth<User>) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(Redirect::to("/dashboard").into_response());
    }

    Ok(inertia::render("Welcome", props! {}).into_response())
}
