//! What a use case needs from outside, and the set of ports it is handed.

use serde_json::Value;

use crate::domains::organization::OrganizationPorts;
use crate::domains::performance::domain::AuditEntry;
use crate::domains::performance::domain::repositories::{
    CheckinRepository, CompetencyRepository, CycleRepository, FeedbackRepository, GoalRepository, MeetingRepository,
    ResultRepository, ReviewRepository,
};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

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
        payload: Value,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Evidence files, sealed away from the database.
pub trait Vault: Send + Sync {
    /// Keeps the contents under a new name that says nothing of whose they are, and returns it.
    fn put(&self, tenant: &Tenant, contents: &[u8]) -> impl Future<Output = laravel::Result<String>> + Send;

    fn get(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// People's bells.
pub trait Team: Send + Sync {
    /// Leaves a notice in the account's bell, once for each `key`.
    fn notify(
        &self,
        tenant: &Tenant,
        user_id: u64,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The platform id of the account, which what is written for one person is bound to.
    fn account_sub(&self, user_id: u64) -> impl Future<Output = laravel::Result<Option<String>>> + Send;

    /// Marks what was told under `key` as dealt with.
    fn settle(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The same for `key` and every key that begins with it and a colon.
    fn settle_under(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Cycles: CycleRepository;
    type Competencies: CompetencyRepository;
    type Goals: GoalRepository;
    type Checkins: CheckinRepository;
    type Reviews: ReviewRepository;
    type Meetings: MeetingRepository;
    type Feedback: FeedbackRepository;
    type Results: ResultRepository;
    type Team: Team;
    type Vault: Vault;
    type Journal: Journal;

    fn cycles(&self) -> &Self::Cycles;
    fn competencies(&self) -> &Self::Competencies;
    fn goals(&self) -> &Self::Goals;
    fn checkins(&self) -> &Self::Checkins;
    fn reviews(&self) -> &Self::Reviews;
    fn meetings(&self) -> &Self::Meetings;
    fn feedback(&self) -> &Self::Feedback;
    fn results(&self) -> &Self::Results;
    fn team(&self) -> &Self::Team;
    fn vault(&self) -> &Self::Vault;
    fn journal(&self) -> &Self::Journal;
    fn organization(&self) -> &OrganizationPorts;
}
