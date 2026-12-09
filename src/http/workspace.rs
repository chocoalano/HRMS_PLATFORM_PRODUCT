use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::model::create;
use laravel::prelude::Session;
use sso_sas::Sso;

use crate::actions::access;
use crate::models::{Tenant, TenantUser, User};

/// The session key holding the platform's id of the tenant someone is working in.
pub const SESSION_KEY: &str = "hrms.tenant";

/// The tenant someone is working in, and who they are there. Every query on tenant data takes its
/// `tenant_id` from `workspace.tenant.id`, never from the request.
///
/// It exists only on routes behind the `ResolveWorkspace` middleware, which has matched the tenant
/// against what the platform allows on this very request.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub user: User,
    pub tenant: Tenant,
    /// Whether the platform makes the person an administrator of HRMS in this tenant.
    pub is_admin: bool,
}

impl Workspace {
    /// The tenant the person works in now: the one in their session if the platform still lets
    /// them in. Only with nothing chosen yet is their single tenant used. `None` means they have to
    /// choose, or have no tenant at all.
    pub async fn open(user: User, sso: &Sso, session: &Session) -> laravel::Result<Option<Self>> {
        let chosen: Option<String> = session.get(SESSION_KEY);
        let platform_tenant = match chosen.as_deref() {
            Some(id) => match sso.tenant(id) {
                Some(tenant) => tenant,
                // The tenant the person was working in is gone. Carrying on in another one would
                // put what they were doing (a form, an import) into a tenant they never chose.
                None => {
                    session.forget(SESSION_KEY);
                    return Ok(None);
                }
            },
            None => match sso.tenants() {
                [only] => only,
                _ => return Ok(None),
            },
        };
        session.put(SESSION_KEY, &platform_tenant.id);

        let tenant = Self::tenant_for(platform_tenant).await?;
        TenantUser::update_or_create(
            TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(user.id),
            create!(TenantUser {
                last_seen_at: laravel::now().timestamp(),
                ..
            }),
        )
        .await?;
        access::ensure_tenant(&tenant, &user).await?;

        Ok(Some(Self {
            is_admin: sso.is_admin(&platform_tenant.id),
            user,
            tenant,
        }))
    }

    /// The local row of a platform tenant, created on first sight and kept in step with the
    /// platform's slug and name.
    async fn tenant_for(platform: &sso_sas::Tenant) -> laravel::Result<Tenant> {
        let slug = platform.slug.clone();
        let name = platform
            .name
            .clone()
            .or_else(|| platform.slug.clone())
            .unwrap_or_else(|| platform.id.clone());

        let tenant = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(platform.id.as_str()),
            create!(Tenant {
                slug: slug.clone(),
                name: name.clone(),
                ..
            }),
        )
        .await?;
        if tenant.slug == slug && tenant.name == name {
            return Ok(tenant);
        }

        Tenant::update_or_create(
            Tenant::sso_tenant_id.eq(platform.id.as_str()),
            create!(Tenant { slug, name, .. }),
        )
        .await
    }

    /// Whether the person holds the permission in this tenant.
    pub async fn can(&self, _permission: &str) -> laravel::Result<bool> {
        Ok(false)
    }

    /// Stops the request with `403` unless the person holds the permission in this tenant.
    pub async fn authorize(&self, permission: &str) -> laravel::Result<()> {
        laravel::abort_unless(self.can(permission).await?, 403)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Workspace {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| {
            laravel::abort_with(
                500,
                "`Workspace` needs the `ResolveWorkspace` middleware on the route, after `Verify`",
            )
        })
    }
}
