//! Which tenant a request or a job works in, and the one way into its database.

pub mod branch_access;
pub mod handlers;
pub mod middleware;
pub mod retention;
mod runtime;
mod scope;
mod tenant;
pub mod workspace;
pub mod zone;

pub use runtime::*;
pub use scope::TenantScope;
pub use tenant::{Tenant, TenantUser, has_database, keep_memberships_in_step};
pub use zone::{date_of, stamp, today};

#[cfg(test)]
mod tests {
    mod context_api_tests;
    mod isolation_tests;
    mod membership_tests;
    mod workspace_tests;
    mod zone_tests;
}
