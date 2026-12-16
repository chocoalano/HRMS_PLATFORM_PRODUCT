//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::{Policy, Withdrawal, WithdrawalStatus};
use crate::shared::tenancy::TenantScope;

/// A policy as it is saved: the secret only when a new one is given.
#[derive(Clone, Debug)]
pub struct PolicySave {
    pub policy: Policy,
    pub secret: Option<String>,
}

/// A withdrawal as it is made.
#[derive(Clone, Debug)]
pub struct NewWithdrawal {
    pub employee_id: u64,
    pub period: String,
    pub requested_on: Date,
    pub amount: i64,
    pub fee: i64,
    pub fee_bearer: super::FeeBearer,
    pub reference: String,
    pub client_key: String,
    pub provider: super::ProviderKind,
    pub terms_version: u32,
    pub requested_by_sub: String,
}

/// How a withdrawal ended up after the provider was called.
#[derive(Clone, Debug)]
pub struct Settlement {
    pub status: WithdrawalStatus,
    pub provider_reference: Option<String>,
    pub error: Option<&'static str>,
    pub at: Timestamp,
}

pub trait EarnedWageRepository: Send + Sync {
    /// Makes one person's withdrawals take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn policy(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Policy>> + Send;

    /// Where payments go, when the switch is on: the address and secret are not in a `Policy`.
    fn target(&self, scope: TenantScope)
    -> impl Future<Output = laravel::Result<Option<super::ProviderTarget>>> + Send;

    fn save_policy(&self, scope: TenantScope, save: &PolicySave) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Records that the person agreed to a version of the terms. Once is enough: `false` when they had.
    fn consent(
        &self,
        scope: TenantScope,
        employee_id: u64,
        version: u32,
        by_sub: &str,
        at: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn consented(
        &self,
        scope: TenantScope,
        employee_id: u64,
        version: u32,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn add(&self, scope: TenantScope, new: &NewWithdrawal) -> impl Future<Output = laravel::Result<Withdrawal>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Withdrawal>>> + Send;

    /// The withdrawal a person already made with this key, so that a repeat is the same one.
    fn by_client_key(
        &self,
        scope: TenantScope,
        employee_id: u64,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Withdrawal>>> + Send;

    /// One person's withdrawals, the newest first.
    fn of(&self, scope: TenantScope, employee_id: u64)
    -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    /// Takes the one try a withdrawal gets: counts it, for whoever asks first. `None` when it is not
    /// waiting for its first, or somebody took it.
    fn claim_first_try(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Withdrawal>>> + Send;

    /// Counts another try of a withdrawal the provider has said it never heard of, for whoever asks
    /// first, given how many tries it had when they looked. `false` when somebody was first.
    fn claim_retry(&self, scope: TenantScope, id: u64, seen: u32)
    -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Writes how the provider answered. `false` when the withdrawal had been settled already.
    fn settle(
        &self,
        scope: TenantScope,
        id: u64,
        settlement: &Settlement,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// What waits for an answer or is not known: first tries not yet made before `before`, and what
    /// was sent and never answered.
    fn unsettled(
        &self,
        scope: TenantScope,
        before: Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    /// A finance person looked: closes a withdrawal that waited for them, with a note. `false` when
    /// it was closed already.
    fn close(
        &self,
        scope: TenantScope,
        id: u64,
        note: &str,
        at: Timestamp,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// How many withdrawals a person made in a pay period that hold room, and their sum owed.
    fn held_in(
        &self,
        scope: TenantScope,
        employee_id: u64,
        period: &str,
    ) -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    /// Paid withdrawals no period carries yet, drawn in or before `through` (a `YYYY-MM`).
    fn repayable(
        &self,
        scope: TenantScope,
        through: &str,
    ) -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    /// Ties these open repayments to a period. Returns how many were free to be.
    fn attach(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Marks repayments a period could not take. Returns how many.
    fn fail(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Lets go of what a period carried or failed. Returns how many.
    fn detach(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// What a period carried becomes taken. Returns those.
    fn deduct(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    /// What an acknowledged period took becomes carried again. Returns those.
    fn reverse(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    /// Moves a failed repayment to a later period and makes it open again. `false` when it was not failed.
    fn postpone(
        &self,
        scope: TenantScope,
        id: u64,
        to_period: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Forgives a failed repayment, with the reason. `false` when it was not failed.
    fn waive(&self, scope: TenantScope, id: u64, reason: &str) -> impl Future<Output = laravel::Result<bool>> + Send;
}
