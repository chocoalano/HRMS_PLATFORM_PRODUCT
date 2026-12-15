use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::{OrAbort, Request, Session};
use laravel::time::Timestamp;
use serde::Serialize;
use sso_sas::Sso;

use crate::shared::auth::User;
use crate::shared::auth::access;
use crate::shared::tenancy;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::{Tenant, TenantUser};

/// The session key holding the platform's id of the tenant someone is working in.
pub const SESSION_KEY: &str = "hrms.tenant";

/// The tenant someone is working in, and who they are there. Every query on tenant data takes its
/// `tenant_id` from `workspace.tenant.id`, never from the request.
///
/// It exists only on routes behind the `resolve_workspace` middleware, or `resolve_bearer_workspace`
/// for the API, which have matched the tenant against what the platform allows on this request.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub user: User,
    pub tenant: Tenant,
    /// Whether the platform makes the person an administrator of HRMS in this tenant.
    pub is_admin: bool,
    /// Whether the platform lets the person act in its console for this tenant. It takes
    /// invitations only from someone who may, so nobody else is offered them.
    pub console: bool,
    /// Whether they are limited to some branches, and so kept out of what concerns the whole
    /// company.
    pub restricted: bool,
}

impl Workspace {
    /// The tenant whose rows this request may read and write.
    pub fn scope(&self) -> TenantScope {
        TenantScope::of(&self.tenant)
    }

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

        Ok(Some(Self::enter(user, platform_tenant).await?))
    }

    /// The person in a tenant the platform has just said they may work in.
    pub async fn enter(user: User, platform: &sso_sas::Tenant) -> laravel::Result<Self> {
        Ok(Self {
            is_admin: platform.is_admin(),
            console: platform.role != "employee",
            restricted: false,
            tenant: Self::tenant_for(platform).await?,
            user,
        })
    }

    /// Notes that the person is here now. The first time they reach a tenant they are given the
    /// `employee` role and then listed in it. The two are in different databases, so the order
    /// matters: nobody is listed without the role, and a visit cut short in between is simply done
    /// again. Later visits only touch `last_seen_at` and clear `revoked_at` (the platform let them
    /// in on this very request), so roles an administrator took away stay away.
    ///
    /// Call it inside `tenancy::run` for the tenant.
    pub async fn visit(&self) -> laravel::Result<()> {
        let (tenant, user) = (&self.tenant, &self.user);
        let here = TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(user.id);
        if TenantUser::query().filter(here.clone()).exists().await? {
            return Self::touch(tenant, user).await;
        }

        access::ensure_tenant(tenant).await?;
        access::once_more_on_race(|| access::grant_default_role(tenant, user)).await?;
        let listed = create!(TenantUser {
            tenant_id: tenant.id,
            user_id: user.id
        })
        .await;

        match listed {
            // Another request of the same person got there first.
            Err(error) if db::is_unique_violation(&error) => Self::touch(tenant, user).await,
            other => other.map(|_| ()),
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
    /// Being an administrator of HRMS on the platform gives `permissions.manage` and
    /// `employees.invite` and nothing else: whatever else they do with people's data is granted to
    /// them like to anyone.
    pub async fn can(&self, permission: &str) -> laravel::Result<bool> {
        use access::permission::{
            EMPLOYEES_EXPORT, EMPLOYEES_IMPORT, EMPLOYEES_INVITE, PAYROLL_MANAGE, PERMISSIONS_MANAGE,
        };

        // These reach every record of the company.
        if self.restricted
            && matches!(
                permission,
                PERMISSIONS_MANAGE | PAYROLL_MANAGE | EMPLOYEES_IMPORT | EMPLOYEES_EXPORT | EMPLOYEES_INVITE
            )
        {
            return Ok(false);
        }
        if permission == EMPLOYEES_INVITE && !self.console {
            return Ok(false);
        }
        if self.is_admin && matches!(permission, PERMISSIONS_MANAGE | EMPLOYEES_INVITE) {
            return Ok(true);
        }

        // Pages ask while rendering, after the request has left the tenant's scope.
        if tenancy::current().is_ok_and(|current| current.tenant_id() == self.tenant.sso_tenant_id) {
            return access::can(&self.user, &self.tenant, permission).await;
        }

        tenancy::run(&self.tenant, async || {
            access::can(&self.user, &self.tenant, permission).await
        })
        .await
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

    /// `authorize` for what concerns the whole company, which someone limited to branches may not
    /// touch.
    pub async fn authorize_company_wide(&self, permission: &str) -> laravel::Result<()> {
        self.authorize(permission).await?;

        laravel::abort_unless(!self.restricted, 403)
    }

    /// `can` for something of the whole company, which someone limited to branches never may.
    pub async fn can_company_wide(&self, permission: &str) -> laravel::Result<bool> {
        Ok(!self.restricted && self.can(permission).await?)
    }

    /// `allows` for a form that changes something of the whole company.
    pub async fn allows_company_wide(request: &Request, permission: &str) -> laravel::Result<bool> {
        let workspace = request.extension::<Self>().or_abort(500)?;
        laravel::abort_unless(!workspace.restricted, 403)?;

        Self::allows(request, permission).await
    }

    /// Judges a write before its fields are validated, for the `authorize` hook of its input:
    /// someone who may not write is refused with `403` whatever they send, and a form opened for
    /// another tenant with `409` even when its fields are wrong, so that a correction sent from a
    /// stale tab can never reach the tenant chosen since.
    pub async fn allows(request: &Request, permission: &str) -> laravel::Result<bool> {
        let workspace = request.extension::<Self>().or_abort(500)?;
        workspace.authorize(permission).await?;
        if request.extension::<ByToken>().is_some() {
            return Ok(true);
        }

        let opened_for = request.parse::<OpenedFor>().ok().and_then(|form| form.tenant);
        workspace.confirm(opened_for.as_deref().unwrap_or_default())?;

        Ok(true)
    }
}

/// Marks a request made with an access token. A token acts for its owner in the one tenant it
/// names, so there is no open page whose tenant could be stale.
#[derive(Clone, Debug)]
pub struct ByToken;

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
                "`Workspace` needs `resolve_workspace` (after `Verify`) or `resolve_bearer_workspace` on the route",
            )
        })
    }
}
