//! Who holds a permission in a tenant, read from the same tables `shared/auth/access.rs` keeps.

use crate::domains::analytics::application::ports::Holders;
use crate::domains::analytics::domain::anomaly::{Privilege, Route};
use crate::shared::auth::access;
use crate::shared::tenancy::Tenant;

pub struct PermissionHolders;

impl Holders for PermissionHolders {
    async fn holding(&self, tenant: &Tenant, permission: &str) -> laravel::Result<Vec<String>> {
        let anywhere = access::holders_anywhere(tenant, permission).await?;

        Ok(anywhere.into_iter().map(|holder| holder.user.sub).collect())
    }

    async fn privileges(&self, tenant: &Tenant, permissions: &[&str]) -> laravel::Result<Vec<Privilege>> {
        let mut found = Vec::new();
        for permission in permissions {
            for holder in access::holders_anywhere(tenant, permission).await? {
                let person = holder.user;
                let roles = access::roles(&person, tenant).await?;
                let named = access::direct_permissions(&person, tenant).await?;

                let mut routes = Vec::new();
                if named.iter().any(|name| name == permission) {
                    routes.push(Route::Direct);
                }
                routes.extend(
                    roles
                        .into_iter()
                        .filter(|role| access::role_permissions(role).contains(permission))
                        .map(Route::Role),
                );
                // Held with neither: the person administers the workspace at the platform.
                if routes.is_empty() {
                    routes.push(Route::Platform);
                }
                found.extend(routes.into_iter().map(|route| Privilege {
                    user_id: person.id,
                    sub: person.sub.clone(),
                    name: person.name.clone(),
                    permission: (*permission).to_owned(),
                    route,
                }));
            }
        }

        Ok(found)
    }
}
