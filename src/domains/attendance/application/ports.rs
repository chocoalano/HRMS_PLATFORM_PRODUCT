//! What a use case needs from outside, and the set of ports it is handed.

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::domains::attendance::domain::AuditEntry;
use crate::domains::attendance::domain::Away;
use crate::domains::attendance::domain::BiometricVerificationProvider;
use crate::domains::attendance::domain::MachineProtocolAdapter;
use crate::domains::attendance::domain::repositories::{
    CalendarRepository, CorrectionRepository, FaceRepository, KioskRepository, MachineRepository, PunchRepository,
    RosterRepository, SiteRepository, SwapRepository,
};
use crate::domains::organization::{Answering, OrganizationPorts};
use crate::shared::auth::User;
use crate::shared::notifications::deadlines::Again;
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

    /// The account's id at the platform, which notices are addressed to. Nothing for one who may
    /// not be told things of this company now.
    fn sub_of(&self, tenant: &Tenant, user_id: u64) -> impl Future<Output = laravel::Result<Option<String>>> + Send;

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

    /// Whether it is time to say again what was told under `key`, when the queue has a limit.
    fn due(
        &self,
        tenant: &Tenant,
        queue: &str,
        key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Again>>> + Send;

    /// Asks those who may decide this employee's attendance, but for the accounts in `except`.
    /// With nobody left, whoever manages access is told.
    fn ask_approvers(
        &self,
        tenant: &Tenant,
        employee_id: u64,
        except: &[String],
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Which company each machine that sends on its own belongs to. It is kept centrally.
pub trait Directory: Send + Sync {
    /// The company and its machine that hold this serial number.
    fn owner(&self, serial: &str) -> impl Future<Output = laravel::Result<Option<(Tenant, u64)>>> + Send;

    /// Gives the serial to the machine; false when another company holds it.
    fn claim(
        &self,
        tenant: &Tenant,
        machine_id: u64,
        serial: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Frees whatever serial the machine held.
    fn release(&self, tenant: &Tenant, machine_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Which company each kiosk belongs to, by what its token hashes to. It is kept centrally, since a
/// kiosk names only its token.
pub trait KioskDirectory: Send + Sync {
    /// The company and the kiosk this token belongs to.
    fn owner(&self, token: &str) -> impl Future<Output = laravel::Result<Option<(Tenant, u64)>>> + Send;

    /// Makes a new token for the kiosk, which replaces any it had, and returns it. It is not kept.
    fn issue(&self, tenant: &Tenant, kiosk_id: u64) -> impl Future<Output = laravel::Result<String>> + Send;

    /// Takes away whatever token the kiosk had.
    fn release(&self, tenant: &Tenant, kiosk_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The code someone's phone shows a kiosk. It says whose it is and until when, and cannot be made
/// or changed by anyone else.
pub trait KioskCodes: Send + Sync {
    fn issue(&self, tenant: &Tenant, employee_id: u64, until: Timestamp) -> laravel::Result<String>;

    /// Whose code it is, when it is ours, whole, and has not run out.
    fn read(&self, tenant: &Tenant, code: &str, now: Timestamp) -> Option<u64>;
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
    type Directory: Directory;
    type Protocol: MachineProtocolAdapter;
    type Kiosks: KioskRepository;
    type Faces: FaceRepository;
    type KioskDirectory: KioskDirectory;
    type KioskCodes: KioskCodes;
    type Biometrics: BiometricVerificationProvider;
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
    fn directory(&self) -> &Self::Directory;
    /// The language the machines that send on their own speak.
    fn protocol(&self) -> &Self::Protocol;
    fn kiosks(&self) -> &Self::Kiosks;
    fn faces(&self) -> &Self::Faces;
    fn kiosk_directory(&self) -> &Self::KioskDirectory;
    fn kiosk_codes(&self) -> &Self::KioskCodes;
    /// Whatever tells faces apart, or nothing.
    fn biometrics(&self) -> &Self::Biometrics;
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
