//! When each machine in use was last heard from. Whoever watches the connections to other systems
//! reads it, and it says nothing of the machine's serial number, its secret, or where it sits.

use laravel::time::Timestamp;

use crate::domains::attendance::application::ports::Ports;
use crate::domains::attendance::domain::repositories::MachineRepository;
use crate::shared::tenancy::TenantScope;

/// One machine that is still in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineActivity {
    pub name: String,
    /// `None` when it has never been heard from.
    pub last_seen_at: Option<Timestamp>,
}

/// The machines that were not retired, by name.
pub async fn of(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<MachineActivity>> {
    Ok(ports
        .machines()
        .machines(scope)
        .await?
        .into_iter()
        .filter(|machine| !machine.archived)
        .map(|machine| MachineActivity {
            name: machine.name,
            last_seen_at: machine.last_seen_at,
        })
        .collect())
}
