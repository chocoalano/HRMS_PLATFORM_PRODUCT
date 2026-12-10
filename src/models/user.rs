use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{create, model, update};
use laravel::time::Timestamp;
use serde_json::json;
use sso_sas::{Account, Identity};

use crate::actions::{audit, linking};
use crate::models::{Employee, Tenant, TenantUser};

/// A person known to the SSO platform. HRMS never holds a password for them.
#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub sub: String,
    pub name: String,
    pub email: String,
    #[default]
    pub email_verified: bool,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[default]
    pub suspended: bool,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Account for User {
    /// A deleted account stays anonymised: a late sync must not write the person's data back.
    async fn sync(identity: &Identity) -> laravel::Result<Self> {
        if let Some(user) = User::first_where(User::sub.eq(identity.sub.as_str())).await?
            && user.deleted_at.is_some()
        {
            return Ok(user);
        }

        let name = identity.name.clone().unwrap_or_default();
        let email = identity.email.clone().unwrap_or_default();
        let email_verified = identity.email_verified;

        let user = User::update_or_create(
            User::sub.eq(identity.sub.as_str()),
            create!(User {
                name,
                email,
                email_verified,
                ..
            }),
        )
        .await?;

        // Only the tenants the platform lets this person into, and only those already known here.
        let platform_ids: Vec<&str> = identity.tenants.iter().map(|tenant| tenant.id.as_str()).collect();
        let tenant_ids: Vec<u64> = Tenant::query()
            .filter(Tenant::sso_tenant_id.is_in(platform_ids))
            .get()
            .await?
            .into_iter()
            .map(|tenant| tenant.id)
            .collect();
        keep_memberships_in_step(&user, &tenant_ids).await?;
        linking::link_by_email(&user, &tenant_ids).await?;

        Ok(user)
    }

    async fn suspended(sub: &str, suspended: bool) -> laravel::Result<()> {
        update!(User::query().filter(User::sub.eq(sub)) { suspended }).await?;
        Ok(())
    }

    /// The row stays so that audit events keep pointing at someone, but it no longer says who.
    /// The employees HR linked to it are HR's data and stay, unlinked, each in its tenant's trail.
    async fn deleted(sub: &str) -> laravel::Result<()> {
        let Some(user) = User::first_where(User::sub.eq(sub)).await? else {
            return Ok(());
        };

        laravel::db::transaction(async |_| {
            let linked = Employee::query()
                .filter(Employee::user_id.eq(user.id))
                .lock_for_update()
                .get()
                .await?;
            update!(Employee::query().filter(Employee::user_id.eq(user.id)) { user_id: None::<u64> }).await?;
            for employee in &linked {
                let tenant = Tenant::find_or_fail(employee.tenant_id).await?;
                audit::record(
                    &tenant,
                    None,
                    "employee.account_unlinked",
                    &employee.employee_number,
                    json!({ "user_id": user.id, "reason": "account_deleted" }),
                )
                .await?;
            }
            update!(User::query().filter(User::id.eq(user.id)) {
                name: "Akun dihapus",
                email: format!("deleted-{}@deleted.invalid", user.id),
                email_verified: false,
                deleted_at: Some(laravel::now().timestamp()),
            })
            .await?;

            Ok(())
        })
        .await?;

        Ok(())
    }
}

/// Marks the tenants the platform no longer lists for the person as revoked, and the ones it lists
/// as active. The rows stay: `tenant_users` is where the person has been.
async fn keep_memberships_in_step(user: &User, tenant_ids: &[u64]) -> laravel::Result<()> {
    let mine = TenantUser::user_id.eq(user.id);
    let listed = TenantUser::tenant_id.is_in(tenant_ids.to_vec());

    update!(TenantUser::query().filter(mine.clone() & listed.clone() & !TenantUser::revoked_at.is_null()) {
        revoked_at: None::<Timestamp>
    })
    .await?;
    update!(TenantUser::query().filter(mine & !listed & TenantUser::revoked_at.is_null()) {
        revoked_at: Some(laravel::now().timestamp())
    })
    .await?;

    Ok(())
}
