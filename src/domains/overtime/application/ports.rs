//! What a use case needs from outside, and the set of ports it is handed.

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::attendance::DayKind;
use crate::domains::organization::OrganizationPorts;
use crate::domains::overtime::domain::AuditEntry;
use crate::domains::overtime::domain::repositories::OvertimeRepository;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// What attendance knows: which days are worked, and when someone was there.
pub trait Attendance: Send + Sync {
    fn week_days(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<u8>> + Send;

    fn day_kinds(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<(Date, DayKind)>>> + Send;

    /// The date where this person works.
    fn today(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<Date>> + Send;

    /// The window as instants on the clock of the person's site, when they were at work during it,
    /// and the shifts due around it.
    fn seen(
        &self,
        scope: TenantScope,
        employee_id: u64,
        day: Date,
        start_minute: u16,
        minutes: u32,
    ) -> impl Future<Output = laravel::Result<Seen>> + Send;

    /// Who stayed past the end of a shift, on which day and for how many minutes.
    fn beyond_shift(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<(u64, Date, u32)>>> + Send;
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub window: (Timestamp, Timestamp),
    /// The stretches at work that touch the window; one still going on has no end.
    pub stretches: Vec<(Timestamp, Option<Timestamp>)>,
    /// The day each shift counts for, and when it starts and ends.
    pub shifts: Vec<(Date, Timestamp, Timestamp)>,
}

/// The audit trail and the outbox, in the tenant's database. Call it in the transaction that makes
/// the change, so that neither is saved without the other. No actor when the system acts.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves an event for the rest of the platform.
    fn publish(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Overtime: OvertimeRepository;
    type Attendance: Attendance;
    type Journal: Journal;

    fn overtime(&self) -> &Self::Overtime;
    fn attendance(&self) -> &Self::Attendance;
    fn journal(&self) -> &Self::Journal;
    fn approvals(&self) -> &ApprovalPorts;
    fn organization(&self) -> &OrganizationPorts;
}
