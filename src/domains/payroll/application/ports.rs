//! What a use case needs from outside, and the set of ports it is handed.

use laravel::time::civil::Date;

use crate::domains::attendance::DayKind;
use crate::domains::organization::OrganizationPorts;
use crate::domains::payroll::domain::repositories::PayrollRepository;
use crate::domains::payroll::domain::{AuditEntry, Unpaid};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Leave without pay and overtime of a period, and what is still undecided in it.
#[derive(Debug, Default)]
pub struct Worked {
    /// Approved leave without pay, as employee and both ends.
    pub unpaid: Vec<(u64, Unpaid)>,
    pub overtime: Vec<Overtime>,
    pub pending_leave: u32,
    pub pending_overtime: u32,
}

/// Approved overtime of one day.
#[derive(Clone, Copy, Debug)]
pub struct Overtime {
    pub employee_id: u64,
    pub day: Date,
    /// Its minutes times twice their multiplier; none until the day has come.
    pub weighted: Option<u32>,
    /// Attendance could not confirm it.
    pub unconfirmed: bool,
}

/// What the other domains know of a period.
pub trait Records: Send + Sync {
    fn days(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<(Date, DayKind)>>> + Send;

    fn worked(&self, scope: TenantScope, from: Date, to: Date) -> impl Future<Output = laravel::Result<Worked>> + Send;
}

/// The audit trail, in the tenant's database. Call it in the transaction that makes the change.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: &User,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Payroll: PayrollRepository;
    type Records: Records;
    type Journal: Journal;

    fn payroll(&self) -> &Self::Payroll;
    fn records(&self) -> &Self::Records;
    fn journal(&self) -> &Self::Journal;
    fn organization(&self) -> &OrganizationPorts;
}
