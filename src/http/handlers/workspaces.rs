use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use sso_sas::Sso;

use crate::http::workspace::{SESSION_KEY, TenantChoice};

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
