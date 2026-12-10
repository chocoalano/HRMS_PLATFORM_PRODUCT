use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::{OrAbort, Request, Session};
use laravel::time::Timestamp;
use serde::Serialize;
use sso_sas::Sso;

use crate::actions::access;
use crate::models::{Tenant, TenantUser, User};

/// The session key holding the platform's id of the tenant someone is working in.
pub const SESSION_KEY: &str = "hrms.tenant";

/// The tenant someone is working in, and who they are there. Every query on tenant data takes its
/// `tenant_id` from `workspace.tenant.id`, never from the request.
///
/// It exists only on routes behind the `resolve_workspace` middleware, which has matched the tenant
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
        Self::visit(&tenant, &user).await?;

        Ok(Some(Self {
            is_admin: sso.is_admin(&platform_tenant.id),
            user,
            tenant,
        }))
    }

    /// Notes that the person is here now. The first time they reach a tenant they are listed in it
    /// and given the `employee` role, both in one transaction so that neither happens without the
    /// other. Later visits only touch `last_seen_at` and clear `revoked_at` (the platform let them
    /// in on this very request), so roles an administrator took away stay away.
    async fn visit(tenant: &Tenant, user: &User) -> laravel::Result<()> {
        let here = TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(user.id);
        if TenantUser::query().filter(here.clone()).exists().await? {
            return Self::touch(tenant, user).await;
        }

        access::ensure_tenant(tenant).await?;
        let joined = db::transaction(async |_| {
            create!(TenantUser {
                tenant_id: tenant.id,
                user_id: user.id
            })
            .await?;

            access::grant_default_role(tenant, user).await
        })
        .await;

        match joined {
            // Another request of the same person got there first and gave the role.
            Err(error) if db::is_unique_violation(&error) => Self::touch(tenant, user).await,
            other => other,
        }
    }

    async fn touch(tenant: &Tenant, user: &User) -> laravel::Result<()> {
        // The platform let the person in on this very request, so whatever marked them as having
        // left no longer holds.
        update!(TenantUser::query().filter(TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(user.id)) {
            last_seen_at: laravel::now().timestamp(),
            revoked_at: None::<Timestamp>,
        })
        .await?;

        Ok(())
    }

    /// The local row of a platform tenant, created on first sight and kept in step with the
    /// platform's slug and name.
    async fn tenant_for(platform: &sso_sas::Tenant) -> laravel::Result<Tenant> {
        let slug = platform.slug.clone();
        let name = name_of(platform);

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
    ///
    /// Being an administrator of HRMS on the platform gives `permissions.manage` and nothing else:
    /// whatever else they do with people's data is granted to them like to anyone.
    pub async fn can(&self, permission: &str) -> laravel::Result<bool> {
        if self.is_admin && permission == access::permission::PERMISSIONS_MANAGE {
            return Ok(true);
        }

        access::can(&self.user, &self.tenant, permission).await
    }

    /// Stops a write with `409` unless the form was opened for the tenant the person works in now.
    /// A page left open in another tab keeps the tenant it was opened for, and writing from it into
    /// the tenant chosen since would put the data where the person did not mean to.
    pub fn confirm(&self, opened_for: &str) -> laravel::Result<()> {
        laravel::abort_unless(self.tenant.sso_tenant_id == opened_for, 409)
    }

    /// Stops the request with `403` unless the person holds the permission in this tenant.
    pub async fn authorize(&self, permission: &str) -> laravel::Result<()> {
        laravel::abort_unless(self.can(permission).await?, 403)
    }

    /// Judges a write before its fields are validated, for the `authorize` hook of its input:
    /// someone who may not write is refused with `403` whatever they send, and a form opened for
    /// another tenant with `409` even when its fields are wrong, so that a correction sent from a
    /// stale tab can never reach the tenant chosen since.
    pub async fn allows(request: &Request, permission: &str) -> laravel::Result<bool> {
        let workspace = request.extension::<Self>().or_abort(500)?;
        workspace.authorize(permission).await?;

        let opened_for = request.parse::<OpenedFor>().ok().and_then(|form| form.tenant);
        workspace.confirm(opened_for.as_deref().unwrap_or_default())?;

        Ok(true)
    }
}

/// The platform tenant a form was opened for, sent back in the field `tenant`.
#[laravel::input]
struct OpenedFor {
    tenant: Option<String>,
}

/// A tenant the platform lets the person into, as pages list it. `id` is the platform's id, which
/// choosing the tenant sends back.
#[derive(Debug, Clone, Serialize)]
pub struct TenantChoice {
    pub id: String,
    pub name: String,
    pub slug: Option<String>,
}

impl From<&sso_sas::Tenant> for TenantChoice {
    fn from(tenant: &sso_sas::Tenant) -> Self {
        Self {
            id: tenant.id.clone(),
            name: name_of(tenant),
            slug: tenant.slug.clone(),
        }
    }
}

/// What a platform tenant is called: its name, else its slug, else its id.
fn name_of(tenant: &sso_sas::Tenant) -> String {
    tenant
        .name
        .clone()
        .or_else(|| tenant.slug.clone())
        .unwrap_or_else(|| tenant.id.clone())
}

impl<S: Send + Sync> FromRequestParts<S> for Workspace {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| {
            laravel::abort_with(
                500,
                "`Workspace` needs the `resolve_workspace` middleware on the route, after `Verify`",
            )
        })
    }
}
