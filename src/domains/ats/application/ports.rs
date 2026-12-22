//! What a use case needs from outside, and the set of ports it is handed.

use std::collections::HashSet;

use laravel::time::civil::Date;
use serde_json::Value;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::ats::domain::AuditEntry;
use crate::domains::ats::domain::repositories::{
    CandidateRepository, InterviewRepository, OfferRepository, OnboardingRepository, PipelineRepository,
    RequisitionRepository, RetentionRepository, SourcingRepository,
};
use crate::domains::employees::{Conflict, Employee, EmployeeDetails, Invitation, Starting, Template};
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

    /// The accounts that may be given onboarding work.
    fn workers(&self, tenant: &Tenant) -> impl Future<Output = laravel::Result<HashSet<u64>>> + Send;

    /// The platform ids of those who keep recruitment, to whom what is late is brought up.
    fn keepers(&self, tenant: &Tenant) -> impl Future<Output = laravel::Result<Vec<String>>> + Send;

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

    /// Removes what was told under keys that start so.
    /// Marks what was told under this key, or under one that begins with it and a colon, as read.
    fn settle_under(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    fn forget(&self, tenant: &Tenant, prefix: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The employee records. Recruitment reads them to find who is there already, and writes them only
/// through their own use cases.
pub trait Staff: Send + Sync {
    /// Everyone on record, those who left included, whatever the person asking is limited to.
    fn everyone(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    fn nik_holders(&self, scope: TenantScope, nik: &str) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// The record linked to the account, one that has not started included.
    fn of_account(
        &self,
        scope: TenantScope,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Employee>>> + Send;

    fn create(
        &self,
        tenant: &Tenant,
        actor: &User,
        details: EmployeeDetails,
        starting: Starting,
    ) -> impl Future<Output = laravel::Result<Result<Employee, Conflict>>> + Send;

    fn keep_nik(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee: &Employee,
        nik: &str,
    ) -> impl Future<Output = laravel::Result<Result<(), Conflict>>> + Send;

    /// Adds the CV to the employee's papers.
    fn keep_cv(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee: &Employee,
        name: String,
        mime: String,
        contents: Vec<u8>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Sets to work someone who is waiting for their first day. `false` when they were not.
    fn start(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn invite(
        &self,
        tenant: &Tenant,
        actor: &User,
        token: Option<String>,
        employee: Employee,
    ) -> impl Future<Output = laravel::Result<Invitation>> + Send;

    /// Where the person's sign-in stands, as the employee pages word it.
    fn access_state(
        &self,
        scope: TenantScope,
        employee: &Employee,
    ) -> impl Future<Output = laravel::Result<&'static str>> + Send;
}

/// What payroll is told of a new hire.
pub trait Wages: Send + Sync {
    /// Records the basic pay from a day. `false` when payroll would not take it.
    fn record(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee_id: u64,
        from: Date,
        basic: i64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Requisitions: RequisitionRepository;
    type Candidates: CandidateRepository;
    type Pipeline: PipelineRepository;
    type Interviews: InterviewRepository;
    type Offers: OfferRepository;
    type Onboarding: OnboardingRepository;
    type Retention: RetentionRepository;
    type Sourcing: SourcingRepository;
    type Staff: Staff;
    type Wages: Wages;
    type Letters: Letters;
    type Team: Team;
    type Vault: Vault;
    type Journal: Journal;

    fn requisitions(&self) -> &Self::Requisitions;
    fn candidates(&self) -> &Self::Candidates;
    fn pipeline(&self) -> &Self::Pipeline;
    fn interviews(&self) -> &Self::Interviews;
    fn offers(&self) -> &Self::Offers;
    fn onboarding(&self) -> &Self::Onboarding;
    fn retention(&self) -> &Self::Retention;
    fn sourcing(&self) -> &Self::Sourcing;
    fn staff(&self) -> &Self::Staff;
    fn wages(&self) -> &Self::Wages;
    fn letters(&self) -> &Self::Letters;
    fn team(&self) -> &Self::Team;
    fn vault(&self) -> &Self::Vault;
    fn journal(&self) -> &Self::Journal;
    fn approvals(&self) -> &ApprovalPorts;
    fn organization(&self) -> &OrganizationPorts;
}
