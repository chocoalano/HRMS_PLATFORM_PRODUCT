//! What a use case needs from outside, and the set of ports it is handed.

use serde_json::Value;

use crate::domains::employees::domain::repositories::{
    AccessRepository, AccountDirectory, AssetRepository, DocumentRepository, EmployeeRepository, EmploymentRepository,
    ExportRequestRepository, HistoryRepository, IdentityRepository, OffboardingRepository, OversightRepository,
    PermissionRepository, ProfileChangeRepository, ReminderRepository, SignatureRepository,
};
use crate::domains::employees::domain::{Account, Applied, AuditEntry, EmployeeEvent, ReminderLine, SignatureReport};
use crate::domains::organization::{Answering, OrganizationPorts, manage_structure};
use crate::shared::auth::User;
use crate::shared::notifications::Aside;
use crate::shared::notifications::deadlines::Again;
use crate::shared::tenancy::{Tenant, TenantScope};

/// What the platform made of a request.
pub enum Answer {
    Accepted(Value),
    Refused { status: u16, code: String, message: String },
}

/// The platform's app-access API, which owns who may log in.
pub trait AppAccess: Send + Sync {
    /// Posts to the tenant's API as this application. An error means the platform could not be
    /// reached. The same `idempotency_key` names the same intent when it is sent again.
    fn call(
        &self,
        tenant: &Tenant,
        path: &str,
        body: &Value,
        idempotency_key: Option<&str>,
    ) -> impl Future<Output = laravel::Result<Answer>> + Send;
}

/// What is kept about a change, in the tenant's database. Call it in the transaction that makes the
/// change, so that neither is saved without the other.
pub trait Journal: Send + Sync {
    /// Appends to the audit trail. `actor` is `None` for what the system does on its own.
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
        event: EmployeeEvent,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// How people are told of things that need them.
pub trait Notices: Send + Sync {
    /// One message to one person, listing what is about to run out in the tenant, unless they
    /// turned email off.
    fn reminder_digest(
        &self,
        tenant: &Tenant,
        to: &Account,
        lines: &[ReminderLine],
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves a notice in the person's bell, once for each `key`.
    fn in_app(
        &self,
        tenant: &Tenant,
        to_sub: &str,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells those who may decide a change of this employee's work that one waits, but for
    /// `aside`. With nobody left, whoever manages access is told.
    fn waiting(
        &self,
        tenant: &Tenant,
        employee_id: u64,
        key: &str,
        title: &str,
        aside: Aside<'_>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The same, of a change of this employee's profile.
    fn profile_waiting(
        &self,
        tenant: &Tenant,
        employee_id: u64,
        key: &str,
        title: &str,
        aside: Aside<'_>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells whoever manages access that nobody may act on this.
    fn stuck(&self, tenant: &Tenant, key: &str, title: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Whether it is time to say again what was told under `key`, when the queue has a limit.
    fn due(
        &self,
        tenant: &Tenant,
        queue: &str,
        key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Again>>> + Send;

    /// What waited under this key has been dealt with.
    fn settled(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Where the files of documents are kept. Nothing reaches disk readable.
pub trait Files: Send + Sync {
    /// Keeps the contents for the tenant and says where.
    fn put(&self, tenant: &Tenant, contents: &[u8]) -> impl Future<Output = laravel::Result<String>> + Send;

    fn get(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Who carries a letter to be signed and reports what became of it.
pub trait SignatureProvider: Send + Sync {
    /// Kept with each letter, and the word in the address it reports to.
    fn name(&self) -> &'static str;

    /// Hands the letter over and returns the provider's reference for it.
    fn send(&self, title: &str, letter: &str) -> impl Future<Output = laravel::Result<String>> + Send;
}

/// Who else has letters out with the provider: a report naming no employee's letter may be theirs.
pub trait OtherSignatures: Send + Sync {
    /// `None` when the reference is not theirs either.
    fn receive<'a>(
        &'a self,
        tenant: &'a Tenant,
        reference: &'a str,
        report: SignatureReport,
        reason: Option<String>,
    ) -> Answering<'a, Option<Applied>>;
}

/// Who else counted on someone taken on who will not come after all: removed, or let go, before
/// their first day. Call it in the transaction that removes or ends the record.
pub trait NoShows: Send + Sync {
    fn never_started<'a>(&'a self, tenant: &'a Tenant, actor: Option<&'a User>, employee_id: u64) -> Answering<'a, ()>;
}

/// Everything the use cases work through. The domain's root wires the real ones; a test hands in
/// its own.
pub trait Ports: Send + Sync {
    type Employees: EmployeeRepository;
    type Access: AccessRepository;
    type Accounts: AccountDirectory;
    type Platform: AppAccess;
    type Journal: Journal;
    type Permissions: PermissionRepository;
    type Identities: IdentityRepository;
    type ProfileChanges: ProfileChangeRepository;
    type Employments: EmploymentRepository;
    type Reminders: ReminderRepository;
    type Notices: Notices;
    type Assets: AssetRepository;
    type Documents: DocumentRepository;
    type Files: Files;
    type History: HistoryRepository;
    type Oversight: OversightRepository;
    type ExportRequests: ExportRequestRepository;
    type Signatures: SignatureRepository;
    type Provider: SignatureProvider;
    type Others: OtherSignatures;
    type Offboarding: OffboardingRepository;
    type NoShows: NoShows;

    fn employees(&self) -> &Self::Employees;
    fn access(&self) -> &Self::Access;
    fn accounts(&self) -> &Self::Accounts;
    fn platform(&self) -> &Self::Platform;
    fn journal(&self) -> &Self::Journal;
    fn permissions(&self) -> &Self::Permissions;
    fn identities(&self) -> &Self::Identities;
    fn profile_changes(&self) -> &Self::ProfileChanges;
    fn employments(&self) -> &Self::Employments;
    fn reminders(&self) -> &Self::Reminders;
    fn notices(&self) -> &Self::Notices;
    fn assets(&self) -> &Self::Assets;
    fn documents(&self) -> &Self::Documents;
    fn files(&self) -> &Self::Files;
    fn history(&self) -> &Self::History;
    fn oversight(&self) -> &Self::Oversight;
    fn export_requests(&self) -> &Self::ExportRequests;
    fn signatures(&self) -> &Self::Signatures;
    fn others(&self) -> &Self::Others;
    fn provider(&self) -> &Self::Provider;
    fn offboarding(&self) -> &Self::Offboarding;
    fn no_shows(&self) -> &Self::NoShows;
    /// The organization's own ports, for the use cases that change it along with a record.
    fn organization(&self) -> &OrganizationPorts;

    /// Whether records follow a structure the tenant has set up.
    fn keeps_structure(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<bool>> + Send {
        manage_structure::uses_structure(self.organization(), scope)
    }
}
