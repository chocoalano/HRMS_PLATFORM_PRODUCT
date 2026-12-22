//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::civil::Date;

use super::{Category, CategoryDetails, Claim, ClaimStatus, ReceiptReading};
use crate::shared::tenancy::TenantScope;

pub trait ReimbursementRepository: Send + Sync {
    /// Makes one person's claims take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Makes whoever sends this same file take turns until the transaction ends.
    fn lock_receipt(&self, scope: TenantScope, hash: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    fn categories(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Category>>> + Send;

    /// Adds the category, or changes the one with this id.
    fn save_category(
        &self,
        scope: TenantScope,
        id: Option<u64>,
        details: &CategoryDetails,
    ) -> impl Future<Output = laravel::Result<Option<Category>>> + Send;

    fn archive_category(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn add(&self, scope: TenantScope, claim: Claim) -> impl Future<Output = laravel::Result<Claim>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Claim>>> + Send;

    /// One person's claims, the newest first.
    fn of(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<Vec<Claim>>> + Send;

    /// Everyone's claims dated from `from` to `to`, by date.
    fn between(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<Claim>>> + Send;

    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Claim>>> + Send;

    /// What the person holds of a category between two dates: claims that count against a limit, each
    /// for what it is worth.
    fn held(
        &self,
        scope: TenantScope,
        employee_id: u64,
        category_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<i64>> + Send;

    /// Keeps what a reader made of a person's receipt, under the file's SHA-256, in place of an
    /// earlier reading of the same file.
    fn keep_reading(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sha256: &str,
        reading: &ReceiptReading,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What was read from this person's file with this SHA-256, if it was.
    fn reading_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sha256: &str,
    ) -> impl Future<Output = laravel::Result<Option<ReceiptReading>>> + Send;

    /// Notes which claim a reading went with.
    fn link_reading(
        &self,
        scope: TenantScope,
        employee_id: u64,
        sha256: &str,
        claim_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Whether a claim that still counts, of anyone, carries this receipt.
    fn receipt_taken(&self, scope: TenantScope, sha256: &str) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Whether the person has a claim that still counts, with all of these the same.
    fn same_claim(
        &self,
        scope: TenantScope,
        employee_id: u64,
        category_id: u64,
        expense_date: Date,
        amount: i64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Moves a claim on; `false` when it was not in `from`.
    fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        from: ClaimStatus,
        to: ClaimStatus,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Records what an approver agreed to, while the claim waits. `false` when it does not.
    fn set_approved(
        &self,
        scope: TenantScope,
        id: u64,
        amount: i64,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Marks an approved claim paid. `false` when it was not approved.
    fn mark_paid(
        &self,
        scope: TenantScope,
        id: u64,
        reference: &str,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Approved claims no period carries yet, dated no later than `through`.
    fn payable(&self, scope: TenantScope, through: Date) -> impl Future<Output = laravel::Result<Vec<Claim>>> + Send;

    fn in_cutoff(&self, scope: TenantScope, cutoff_id: u64)
    -> impl Future<Output = laravel::Result<Vec<Claim>>> + Send;

    /// Ties these approved claims to a period. Returns how many were free to be.
    fn attach(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn detach(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Takes back the payment of what a period carried, as when it is opened again after it was
    /// acknowledged: the claims are approved again. Returns the claims it took back.
    fn reverse(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<Vec<Claim>>> + Send;

    /// Pays what a period carries. Returns how many.
    fn settle(
        &self,
        scope: TenantScope,
        cutoff_id: u64,
        reference: &str,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;
}
