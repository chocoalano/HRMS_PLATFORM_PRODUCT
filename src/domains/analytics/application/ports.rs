//! What a use case needs from outside, and the set of ports it is handed.

use serde_json::Value;

use crate::domains::analytics::domain::anomaly::Privilege;
use crate::domains::analytics::domain::dataset::{Feed, FeedQuery};
use crate::domains::analytics::domain::repositories::{
    AnomalyRepository, AuditReader, CertificationRepository, GovernanceRepository, GrantRepository, ReportRepository,
    RunRepository, SettingsRepository,
};
use crate::domains::analytics::domain::trail::Viewer;
use crate::domains::analytics::domain::{Audience, AuditEntry};
use crate::shared::auth::User;
use crate::shared::tenancy::branch_access::Seen;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The journal of a tenant, in its own database. Call it in the transaction that makes the change,
/// so that neither is saved without the other.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: &User,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves an event for the rest of the platform.
    fn publish(
        &self,
        tenant: &Tenant,
        actor: &User,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Who holds a permission in the tenant.
pub trait Holders: Send + Sync {
    /// The platform ids of those who hold it and may be told anything of the tenant now.
    fn holding(&self, tenant: &Tenant, permission: &str) -> impl Future<Output = laravel::Result<Vec<String>>> + Send;

    /// Everyone the platform lets in who holds one of these permissions, and by which way: a role, a
    /// grant by name, or administering the workspace.
    fn privileges(
        &self,
        tenant: &Tenant,
        permissions: &[&str],
    ) -> impl Future<Output = laravel::Result<Vec<Privilege>>> + Send;
}

/// How far a person's view reaches, and whom it reaches.
pub struct Scoped {
    pub audience: Audience,
    /// The employees it reaches; `None` is everyone.
    pub people: Seen,
    /// The branches a grant limits the person to; none when none does.
    pub branches: Vec<u64>,
}

/// Works out the audience of a person from what the platform and the structure say of them.
pub trait Audiences: Send + Sync {
    /// `None` when the person holds no analytics view here or may not sign in now.
    fn of(&self, tenant: &Tenant, user: &User) -> impl Future<Output = laravel::Result<Option<Scoped>>> + Send;
}

/// The rows the domains publish. A feed reads in the tenant's database, and as much of the people
/// of the tenant as the request it is called in may see; it is told nothing else about who is asking.
pub trait Feeds: Send + Sync {
    fn rows(
        &self,
        scope: TenantScope,
        dataset: &str,
        query: &FeedQuery,
    ) -> impl Future<Output = laravel::Result<Feed>> + Send;
}

/// Where the file a run makes is kept: sealed, in the tenant's own folder.
pub trait Outputs: Send + Sync {
    /// Keeps the contents, and returns where.
    fn keep(&self, tenant: &Tenant, contents: &[u8]) -> impl Future<Output = laravel::Result<String>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What was kept at the path.
    fn read(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;
}

/// People's bells.
pub trait Team: Send + Sync {
    /// Leaves a notice in the bell of the account, once for each `key`.
    fn notify(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Tells whoever manages access that nobody may act on this.
    fn stuck(&self, tenant: &Tenant, key: &str, title: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Marks what was told under `key` as dealt with.
    fn settle(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Who and where the platform says a job is about: a job carries only names, and finds the rest here.
pub trait Accounts: Send + Sync {
    /// A tenant, by the platform's id of it.
    fn tenant(&self, public_id: &str) -> impl Future<Output = laravel::Result<Tenant>> + Send;

    /// Every tenant known here, for work that goes through them all.
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;

    /// A person, by the platform's id of them, deleted or suspended ones included: whether they may
    /// still look is the audience's to say.
    fn user(&self, sub: &str) -> impl Future<Output = laravel::Result<Option<User>>> + Send;

    /// Whether the platform no longer lets the person into the tenant: suspended, deleted, or taken
    /// out of it. A person it does not know is shut out.
    fn shut_out(&self, tenant: &Tenant, sub: &str) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// What a person who reads the trail may know of the people in it.
pub trait Viewers: Send + Sync {
    /// Whether the person may name employees, and which of them their view reaches.
    fn of(&self, tenant: &Tenant, user: &User) -> impl Future<Output = laravel::Result<Viewer>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Certifications: CertificationRepository;
    type Settings: SettingsRepository;
    type Definitions: ReportRepository;
    type Runs: RunRepository;
    type Outputs: Outputs;
    type Accounts: Accounts;
    type Journal: Journal;
    type Holders: Holders;
    type Audiences: Audiences;
    type Feeds: Feeds;
    type Grants: GrantRepository;
    type Team: Team;
    type Trail: AuditReader;
    type Governance: GovernanceRepository;
    type Viewers: Viewers;
    type Anomalies: AnomalyRepository;

    fn certifications(&self) -> &Self::Certifications;
    fn settings(&self) -> &Self::Settings;
    fn definitions(&self) -> &Self::Definitions;
    fn runs(&self) -> &Self::Runs;
    fn outputs(&self) -> &Self::Outputs;
    fn accounts(&self) -> &Self::Accounts;
    fn journal(&self) -> &Self::Journal;
    fn holders(&self) -> &Self::Holders;
    fn audiences(&self) -> &Self::Audiences;
    fn feeds(&self) -> &Self::Feeds;
    fn grants(&self) -> &Self::Grants;
    fn team(&self) -> &Self::Team;
    fn trail(&self) -> &Self::Trail;
    fn governance(&self) -> &Self::Governance;
    fn viewers(&self) -> &Self::Viewers;
    fn anomalies(&self) -> &Self::Anomalies;
}
