//! What a reader of the trail may know of the people in it, from what the platform says they hold.

use crate::domains::analytics::application::ports::Viewers;
use crate::domains::analytics::domain::trail::Viewer;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::{Tenant, TenantScope, TenantUser, branch_access};

pub struct ReaderViewers;

impl Viewers for ReaderViewers {
    async fn of(&self, tenant: &Tenant, user: &User) -> laravel::Result<Viewer> {
        let scope = TenantScope::of(tenant);
        // Whoever may not sign in now, or does not hold the permission, is told no names.
        let names = access::shut_out(scope, vec![user.id]).await?.is_empty()
            && access::can(user, tenant, permission::EMPLOYEES_VIEW).await?;
        if !names {
            return Ok(Viewer { names, seen: None });
        }

        // A platform administrator is never limited to branches, as in every other request.
        let administers = TenantUser::query()
            .filter(
                TenantUser::tenant_id.eq(tenant.id) & TenantUser::user_id.eq(user.id) & TenantUser::is_admin.eq(true),
            )
            .exists()
            .await?;
        let seen = if administers {
            None
        } else {
            branch_access::seen_by(scope, user.id).await?
        };

        Ok(Viewer { names, seen })
    }
}
