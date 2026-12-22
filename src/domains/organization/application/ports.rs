//! What a use case needs from outside, and the set of ports it is handed.

use std::pin::Pin;
use std::sync::Arc;

use laravel::time::civil::Date;

use crate::domains::organization::domain::repositories::{
    AnnouncementRepository, PlaceRepository, ReportingRepository, StructureRepository, TimeZoneRepository,
};
use crate::domains::organization::domain::{AuditEntry, Field, Person};
use crate::shared::auth::User;
use crate::shared::notifications::Aside;
use crate::shared::notifications::deadlines::Again;
use crate::shared::tenancy::{Tenant, TenantScope};

/// A future behind `dyn`, which `async fn` in a trait can't be.
pub type Answering<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// The people of a tenant, served by whoever keeps their records. The application registers it in
/// the container, so that the organization depends on no other domain.
pub trait People: Send + Sync {
    /// Everyone with a record, those who left included, by number.
    fn all(&self, scope: TenantScope) -> Answering<'_, Vec<Person>>;

    /// Renames a department or position on every record that names it, and says how many. Call it
    /// in the transaction that renames.
    fn rename<'a>(&'a self, scope: TenantScope, field: Field, from: &'a str, to: &'a str) -> Answering<'a, u64>;
}

/// What another domain keeps under a department's or a position's name. A rename tells each, in
/// its own transaction, so that none is left pointing at a name that is gone.
pub trait NamedRecords: Send + Sync {
    fn rename<'a>(&'a self, scope: TenantScope, field: Field, from: &'a str, to: &'a str) -> Answering<'a, ()>;
}

/// Everyone who keeps such names. The application registers them in the container, since they all
/// depend on the organization already.
pub struct NameKeepers(pub Vec<Arc<dyn NamedRecords>>);

/// When the pay period closes, served by whoever runs payroll. The application registers it in the
/// container, since payroll already depends on the organization.
pub trait PayCalendar: Send + Sync {
    /// The last day of a period, or `None` when periods are calendar months.
    fn cutoff_day(&self, scope: TenantScope) -> Answering<'_, Option<u8>>;

    /// How many periods have their figures fixed, by locking or by handing them to finance, and are
    /// not yet acknowledged.
    fn fixed_periods(&self, scope: TenantScope) -> Answering<'_, usize>;

    /// Whether any of these days is in a period whose figures are fixed, so that nothing may change
    /// its pay any more. Call it in the transaction that makes such a change: a lock waits for it.
    fn closed(&self, scope: TenantScope, from: Date, to: Date) -> Answering<'_, bool>;
}

/// What is kept about a change, in the tenant's database. Call it in the transaction that makes the
/// change, so that neither is saved without the other.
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
        payload: serde_json::Value,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// How people are told of what waits for them, or was announced.
pub trait Notices: Send + Sync {
    /// Tells those who may decide for this employee that something waits, but for `aside`. With
    /// nobody left, whoever manages access is told.
    fn waiting(
        &self,
        tenant: &Tenant,
        employee_id: u64,
        key: &str,
        title: &str,
        aside: Aside<'_>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells whoever proposed something what became of it.
    fn answered(
        &self,
        tenant: &Tenant,
        to_sub: &str,
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Whether it is time to say again what was told under `key`, when the queue has a limit.
    fn due(
        &self,
        tenant: &Tenant,
        queue: &str,
        key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Again>>> + Send;

    /// What waited under this key has been dealt with.
    fn settled(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells these accounts of an announcement.
    fn announce(
        &self,
        tenant: &Tenant,
        accounts: &[u64],
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// This person has seen what was told under this key.
    fn seen(&self, tenant: &Tenant, user_id: u64, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Files that only the application may serve.
pub trait Files: Send + Sync {
    /// Keeps the contents in the tenant's folder, and returns where.
    fn keep(&self, tenant: &Tenant, contents: &[u8]) -> impl Future<Output = laravel::Result<String>> + Send;

    fn read(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Every tenant there is, for work that runs without anyone asking.
pub trait Directory: Send + Sync {
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones; a test hands in
/// its own.
pub trait Ports: Send + Sync {
    type Places: PlaceRepository;
    type Structure: StructureRepository;
    type Zones: TimeZoneRepository;
    type Reporting: ReportingRepository;
    type People: People;
    type Pay: PayCalendar;
    type Journal: Journal;
    type Notices: Notices;
    type Announcements: AnnouncementRepository;
    type Files: Files;
    type Directory: Directory;

    fn places(&self) -> &Self::Places;
    fn structure(&self) -> &Self::Structure;
    fn zones(&self) -> &Self::Zones;
    fn reporting(&self) -> &Self::Reporting;
    fn people(&self) -> &Self::People;
    fn pay(&self) -> &Self::Pay;
    fn journal(&self) -> &Self::Journal;
    fn notices(&self) -> &Self::Notices;
    fn announcements(&self) -> &Self::Announcements;
    fn files(&self) -> &Self::Files;
    fn directory(&self) -> &Self::Directory;
}
