//! What a use case needs from outside, and the set of ports it is handed.

use laravel::time::civil::Date;
use serde_json::Value;

use crate::domains::attendance::domain::AuditEntry;
use crate::domains::attendance::domain::Away;
use crate::domains::attendance::domain::repositories::{
    CalendarRepository, CorrectionRepository, MachineRepository, PunchRepository, RosterRepository, SiteRepository,
    SwapRepository,
};
use crate::domains::organization::{Answering, OrganizationPorts};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// What is kept about a change, in the tenant's database. Call it in the transaction that makes the
/// change, so that neither is saved without the other. No actor when the system acts.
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

/// Papers and pictures kept sealed, outside the database.
pub trait PrivateFiles: Send + Sync {
    /// Keeps the contents in the tenant's folder of that kind, and returns where.
    fn keep(
        &self,
        tenant: &Tenant,
        kind: &str,
        contents: &[u8],
    ) -> impl Future<Output = laravel::Result<String>> + Send;

    fn read(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The platform's side of work nobody asked for by hand.
pub trait Outreach: Send + Sync {
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;

    /// The account's id at the platform, which notices are addressed to.
    fn sub_of(&self, user_id: u64) -> impl Future<Output = laravel::Result<Option<String>>> + Send;

    /// Leaves a notice on the bell, once for each key.
    fn notify(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
        link: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What waited under this key has been dealt with.
    fn settled(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells again those told under `key`, when the queue has a limit that says so.
    fn chase(&self, tenant: &Tenant, queue: &str, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The platform's ids of those who may decide anyone's attendance.
    fn approvers(&self, tenant: &Tenant) -> impl Future<Output = laravel::Result<Vec<String>>> + Send;
}

/// Approved leave, served by whoever keeps it. The application registers it in the container,
/// since leave already depends on attendance for the working days.
pub trait TimeOff: Send + Sync {
    /// Who has approved leave on which days of the stretch.
    fn away(&self, scope: TenantScope, from: Date, to: Date) -> Answering<'_, Vec<(u64, Date, Away)>>;
}

/// Everything the use cases work through. The domain's root wires the real ones; a test hands in
/// its own.
pub trait Ports: Send + Sync {
    type Sites: SiteRepository;
    type Rosters: RosterRepository;
    type Punches: PunchRepository;
    type Corrections: CorrectionRepository;
    type Swaps: SwapRepository;
    type Machines: MachineRepository;
    type Files: PrivateFiles;
    type Outreach: Outreach;
    type Journal: Journal;
    type Calendar: CalendarRepository;
    type TimeOff: TimeOff;

    fn sites(&self) -> &Self::Sites;
    fn rosters(&self) -> &Self::Rosters;
    fn punches(&self) -> &Self::Punches;
    fn corrections(&self) -> &Self::Corrections;
    fn swaps(&self) -> &Self::Swaps;
    fn machines(&self) -> &Self::Machines;
    fn files(&self) -> &Self::Files;
    fn outreach(&self) -> &Self::Outreach;
    fn journal(&self) -> &Self::Journal;
    fn calendar(&self) -> &Self::Calendar;
    fn time_off(&self) -> &Self::TimeOff;
    /// Who the people are, who they report to and where the company works.
    fn organization(&self) -> &OrganizationPorts;

    /// The tenant an unsigned-in caller names, by the platform's id for it.
    fn outreach_tenant(&self, public_id: &str) -> impl Future<Output = laravel::Result<Option<Tenant>>> + Send {
        async move {
            let tenants = self.outreach().tenants().await?;

            Ok(tenants.into_iter().find(|tenant| tenant.sso_tenant_id == public_id))
        }
    }
}
