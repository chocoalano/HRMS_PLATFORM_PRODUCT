use super::Tenant;

/// The verified tenant a repository works for. It is made from a tenant the platform let the person
/// into, never from a number a request sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TenantScope(u64);

impl TenantScope {
    pub fn of(tenant: &Tenant) -> Self {
        Self(tenant.id)
    }

    /// The local id the tenant's rows carry.
    pub fn id(self) -> u64 {
        self.0
    }
}
