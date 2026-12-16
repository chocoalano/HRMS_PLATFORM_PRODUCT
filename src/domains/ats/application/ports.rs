//! What a use case needs from outside, and the set of ports it is handed.

use std::collections::HashSet;

use serde_json::Value;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::ats::domain::AuditEntry;
use crate::domains::ats::domain::repositories::{
    CandidateRepository, InterviewRepository, OfferRepository, PipelineRepository, RequisitionRepository,
};
use crate::domains::employees::Template;
use crate::domains::organization::OrganizationPorts;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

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

/// CVs and consent evidence, sealed away from the database.
pub trait Vault: Send + Sync {
    /// Keeps the contents under a new name that says nothing of whose they are, and returns it.
    fn put(&self, tenant: &Tenant, contents: &[u8]) -> impl Future<Output = laravel::Result<String>> + Send;

    fn get(&self, path: &str) -> impl Future<Output = laravel::Result<Vec<u8>>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The company's letters and who carries them to be signed, which the employee records keep.
pub trait Letters: Send + Sync {
    fn templates(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Template>>> + Send;

    /// The signature provider's name, kept with what it was given.
    fn provider(&self) -> &'static str;

    /// Hands a letter to the provider and returns its reference for it.
    fn hand_over(&self, title: &str, letter: &str) -> impl Future<Output = laravel::Result<String>> + Send;
}

/// The company's own people, as far as recruitment goes: who may score, and their bells.
pub trait Team: Send + Sync {
    /// The accounts that may score candidates.
    fn evaluators(&self, tenant: &Tenant) -> impl Future<Output = laravel::Result<HashSet<u64>>> + Send;

    /// Leaves a notice in the account's bell, once for each `key`.
    fn notify(
        &self,
        tenant: &Tenant,
        user_id: u64,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The same, of an account known by its platform id.
    fn tell(
        &self,
        tenant: &Tenant,
        sub: &str,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Marks what was told under `key` as dealt with.
    fn settle(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Requisitions: RequisitionRepository;
    type Candidates: CandidateRepository;
    type Pipeline: PipelineRepository;
    type Interviews: InterviewRepository;
    type Offers: OfferRepository;
    type Letters: Letters;
    type Team: Team;
    type Vault: Vault;
    type Journal: Journal;

    fn requisitions(&self) -> &Self::Requisitions;
    fn candidates(&self) -> &Self::Candidates;
    fn pipeline(&self) -> &Self::Pipeline;
    fn interviews(&self) -> &Self::Interviews;
    fn offers(&self) -> &Self::Offers;
    fn letters(&self) -> &Self::Letters;
    fn team(&self) -> &Self::Team;
    fn vault(&self) -> &Self::Vault;
    fn journal(&self) -> &Self::Journal;
    fn approvals(&self) -> &ApprovalPorts;
    fn organization(&self) -> &OrganizationPorts;
}
