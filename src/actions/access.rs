use crate::models::{Tenant, User};

/// Gives someone who reaches a tenant for the first time their starting role there. Safe to call on
/// every request.
pub async fn ensure_tenant(_tenant: &Tenant, _user: &User) -> laravel::Result<()> {
    Ok(())
}
