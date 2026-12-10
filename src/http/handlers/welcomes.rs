use laravel::auth::Auth;
use laravel::http::{IntoResponse, Redirect, Response};
use laravel::inertia::{self, props};

use crate::models::User;

/// The page a guest lands on, also after signing out or a refused sign-in: the history of whoever
/// used the browser before is cleared, so the back button cannot bring their pages back.
pub async fn show(auth: Auth<User>) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(Redirect::to("/dashboard").into_response());
    }
    inertia::clear_history()?;

    Ok(inertia::render("Welcome", props! {}).into_response())
}
