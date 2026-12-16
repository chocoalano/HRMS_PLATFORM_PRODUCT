use std::collections::BTreeMap;

use laravel::auth::Auth;
use laravel::http::{Next, Response, middleware};
use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde::Serialize;
use sso_sas::Sso;

use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::notifications;
use crate::shared::tenancy;
use crate::shared::tenancy::workspace::{TenantChoice, Workspace};
use crate::shared::tenancy::zone::{self, TenantZone};

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    /// `auth` starts as a guest's. Who is signed in is only known once `Verify` has run after this,
    /// so [`share_auth`] and `resolve_workspace` share it again for them.
    async fn share(&self, _request: &Request) -> laravel::Result<Props> {
        Ok(props! {
            appName => laravel::config().app.name.clone(),
            auth => SharedAuth::guest(),
        })
    }

    /// Pages are encrypted in the browser's history, so that once someone signs out the back button
    /// shows nothing of what they saw. Browsers offer the encryption only over HTTPS and on
    /// `localhost`; `app.ts` keeps pages unencrypted elsewhere.
    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}

/// Shares who is signed in and the tenants they may choose from, on the routes behind `Verify`.
#[middleware]
pub async fn share_auth(sso: Sso, auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    inertia::share("auth", SharedAuth::person(&sso, &user))?;

    Ok(next.run(request).await)
}

/// Shares `auth` for someone working in a tenant: which one, and what they may do there. The
/// permissions are checked only when a page renders, not for a write that redirects.
pub fn share_workspace(sso: &Sso, workspace: &Workspace) -> laravel::Result<()> {
    let mut auth = SharedAuth::person(sso, &workspace.user);
    auth.tenant = Some(ActiveTenant {
        name: workspace.tenant.name.clone(),
        slug: workspace.tenant.slug.clone(),
    });
    auth.is_admin = workspace.is_admin;
    auth.restricted = workspace.restricted;
    let workspace = workspace.clone();

    inertia::share(
        "auth",
        inertia::lazy(async move || -> laravel::Result<SharedAuth> {
            // One scope for all of them, not one per permission.
            tenancy::run(&workspace.tenant, async || {
                for name in permission::ALL {
                    auth.can.insert(name, workspace.can(name).await?);
                }
                auth.unread = notifications::unread(&workspace.tenant, &workspace.user.sub).await?;
                auth.time_zone = ShownZone::of(&zone::zone());

                Ok(auth)
            })
            .await
        }),
    )
}

/// The `auth` prop of every page. Only what the pages show: no platform `sub`, tokens or local ids.
#[derive(Serialize)]
struct SharedAuth {
    user: Option<Person>,
    tenant: Option<ActiveTenant>,
    tenants: Vec<TenantChoice>,
    can: BTreeMap<&'static str, bool>,
    is_admin: bool,
    /// Limited to some branches, so shown only their people and none of the company-wide settings.
    restricted: bool,
    /// Notices waiting in the person's bell.
    unread: u64,
    /// The clock the company's days and times are shown by.
    time_zone: ShownZone,
}

#[derive(Serialize)]
struct ShownZone {
    name: String,
    label: String,
}

impl ShownZone {
    fn of(zone: &TenantZone) -> Self {
        Self {
            name: zone.name().to_owned(),
            label: zone.label(laravel::now().timestamp()),
        }
    }
}

#[derive(Serialize)]
struct Person {
    name: String,
    email: String,
}

#[derive(Serialize)]
struct ActiveTenant {
    name: String,
    slug: Option<String>,
}

impl SharedAuth {
    fn guest() -> Self {
        Self {
            user: None,
            tenant: None,
            tenants: Vec::new(),
            can: permission::ALL.into_iter().map(|name| (name, false)).collect(),
            is_admin: false,
            restricted: false,
            unread: 0,
            time_zone: ShownZone::of(&TenantZone::standard()),
        }
    }

    /// Someone signed in who has not chosen a tenant yet, so holds nothing.
    fn person(sso: &Sso, user: &User) -> Self {
        Self {
            user: Some(Person {
                name: user.name.clone(),
                email: user.email.clone(),
            }),
            tenants: sso.tenants().iter().map(TenantChoice::from).collect(),
            ..Self::guest()
        }
    }
}
