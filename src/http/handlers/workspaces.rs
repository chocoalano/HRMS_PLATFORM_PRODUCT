use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use sso_sas::Sso;

use crate::http::workspace::SESSION_KEY;

#[laravel::input]
#[validate(authenticated)]
pub struct ChooseWorkspace {
    #[validate(required)]
    tenant: String,
}

#[derive(Serialize)]
struct Choice {
    id: String,
    name: String,
    slug: Option<String>,
}

/// The tenants the platform lets this person into, to choose from. It is empty for someone who has
/// none, and the page then explains that.
pub async fn index(sso: Sso) -> Page {
    let tenants: Vec<Choice> = sso
        .tenants()
        .iter()
        .map(|tenant| Choice {
            id: tenant.id.clone(),
            name: tenant
                .name
                .clone()
                .or_else(|| tenant.slug.clone())
                .unwrap_or_else(|| tenant.id.clone()),
            slug: tenant.slug.clone(),
        })
        .collect();

    inertia::render("Workspaces", props! { tenants => tenants })
}

pub async fn store(sso: Sso, session: Session, Valid(form): Valid<ChooseWorkspace>) -> laravel::Result<Redirect> {
    laravel::abort_unless(sso.is_member(&form.tenant), 403)?;
    session.put(SESSION_KEY, &form.tenant);

    Ok(Redirect::to("/dashboard"))
}
