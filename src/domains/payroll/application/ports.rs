//! What a use case needs from outside, and the set of ports it is handed.

use std::collections::{HashMap, HashSet};

use laravel::time::civil::Date;
use serde_json::Value;

use crate::domains::attendance::DayKind;
use crate::domains::cash_advance::Installment;
use crate::domains::earned_wage::Withdrawal;
use crate::domains::integrations::Delivery;
use crate::domains::organization::OrganizationPorts;
use crate::domains::payroll::domain::repositories::{CutoffRepository, PayrollRepository};
use crate::domains::payroll::domain::{AuditEntry, Unpaid};
use crate::domains::reimbursement::Claim;
use crate::domains::statutory::{Assessment, Profile, Request, TaxIds, Taxpayer};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Leave without pay and overtime of a period, and what is still undecided in it.
#[derive(Debug, Default)]
pub struct Worked {
    /// Approved leave without pay, as employee and both ends.
    pub unpaid: Vec<(u64, Unpaid)>,
    pub overtime: Vec<Overtime>,
    pub pending_leave: u32,
    pub pending_overtime: u32,
}

/// Approved overtime of one day.
#[derive(Clone, Copy, Debug)]
pub struct Overtime {
    pub employee_id: u64,
    pub day: Date,
    /// Its minutes times twice their multiplier; none until the day has come.
    pub weighted: Option<u32>,
    /// Attendance could not confirm it.
    pub unconfirmed: bool,
}

/// What the other domains know of a period.
pub trait Records: Send + Sync {
    fn days(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<(Date, DayKind)>>> + Send;

    fn worked(&self, scope: TenantScope, from: Date, to: Date) -> impl Future<Output = laravel::Result<Worked>> + Send;
}

/// The audit trail, in the tenant's database. Call it in the transaction that makes the change.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: &User,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves an event for the rest of the platform, in the same transaction as the change.
    fn publish(
        &self,
        tenant: &Tenant,
        actor: &User,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// What a category of claims has taken of its yearly limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryUse {
    pub name: String,
    pub per_year: Option<i64>,
    pub used: i64,
}

/// What reimbursement tells payroll, and what payroll tells it back.
pub trait Claims: Send + Sync {
    /// Approved claims no period carries yet, dated no later than `through`.
    fn payable(&self, scope: TenantScope, through: Date) -> impl Future<Output = laravel::Result<Vec<Claim>>> + Send;

    /// The categories whose claims are taxed.
    fn taxable(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashSet<u64>>> + Send;

    /// What each category has taken in the days given, by claims that still count against it.
    fn category_use(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<CategoryUse>>> + Send;

    /// Claims dated in the days that are still waiting for a decision.
    fn pending_between(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<usize>> + Send;

    fn attach(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn detach(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Approves again what an acknowledged period paid.
    fn reverse(
        &self,
        tenant: &Tenant,
        actor: &User,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Pays what a period carries.
    fn settle(
        &self,
        tenant: &Tenant,
        actor: &User,
        cutoff_id: u64,
        reference: &str,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;
}

/// What cash advances tell payroll, and what payroll tells them back.
pub trait Advances: Send + Sync {
    /// Installments waiting to be taken up to a month, as the employee they are of and the
    /// installment.
    fn due(
        &self,
        scope: TenantScope,
        period: &str,
    ) -> impl Future<Output = laravel::Result<Vec<(u64, Installment)>>> + Send;

    /// The most of a period's pay that installments may take, in percent.
    fn deduction_percent(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<u8>> + Send;

    fn attach(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Marks installments the pay could not carry.
    fn fail(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn detach(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Schedules again what an acknowledged period took.
    fn reverse(
        &self,
        tenant: &Tenant,
        actor: &User,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<usize>> + Send;

    /// Takes what a period carries, and settles the advances with nothing left.
    fn deduct(
        &self,
        tenant: &Tenant,
        actor: &User,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<usize>> + Send;

    /// Moves a failed installment to the end of its schedule. `false` when it cannot be moved.
    fn postpone(
        &self,
        tenant: &Tenant,
        actor: &User,
        installment_id: u64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Forgives a failed installment. `false` when it cannot be forgiven.
    fn waive(
        &self,
        tenant: &Tenant,
        actor: &User,
        installment_id: u64,
        reason: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The employees who still owe on an advance that is being taken back.
    fn owing(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashSet<u64>>> + Send;

    /// What is still owed on advances being taken back.
    fn outstanding(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<i64>> + Send;

    /// By employee, the principal they owe at the start of a month and the interest their
    /// installment of that month carries.
    fn lent(
        &self,
        scope: TenantScope,
        period: &str,
    ) -> impl Future<Output = laravel::Result<HashMap<u64, (i64, i64)>>> + Send;
}

/// What earned wage tells payroll, and what payroll tells it back.
pub trait EarnedWages: Send + Sync {
    /// Withdrawals paid out and not yet taken back by any period, drawn in or before the period.
    fn due(&self, scope: TenantScope, period: &str) -> impl Future<Output = laravel::Result<Vec<Withdrawal>>> + Send;

    fn attach(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Marks repayments the pay could not carry.
    fn fail(
        &self,
        scope: TenantScope,
        ids: &[u64],
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn detach(&self, scope: TenantScope, cutoff_id: u64) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Takes what an acknowledged period carries.
    fn deduct(
        &self,
        tenant: &Tenant,
        actor: &User,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<usize>> + Send;

    /// Puts back what an acknowledged period had taken.
    fn reverse(
        &self,
        tenant: &Tenant,
        actor: &User,
        cutoff_id: u64,
    ) -> impl Future<Output = laravel::Result<usize>> + Send;

    /// Moves a failed repayment to the period after the one it failed in. `false` when it cannot be moved.
    fn postpone(
        &self,
        tenant: &Tenant,
        actor: &User,
        withdrawal_id: u64,
        failed_in: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Forgives a failed repayment. `false` when it cannot be forgiven.
    fn waive(
        &self,
        tenant: &Tenant,
        actor: &User,
        withdrawal_id: u64,
        reason: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// How many withdrawals have no answer from the provider yet, or an unknown one.
    fn unsettled(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<usize>> + Send;

    /// The employees who still owe a withdrawal.
    fn owing(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashSet<u64>>> + Send;
}

/// What the tenant has to send payroll to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
    Missing,
    Inactive,
    Active,
}

/// What payroll hands to the accounting system, and what became of it. Served by `integrations`.
pub trait Deliveries: Send + Sync {
    /// Leaves an event for the tenant's accounting endpoint, when it has an active one. Call it in
    /// the transaction of the change it tells of. `true` when a delivery was made.
    fn enqueue(
        &self,
        tenant: &Tenant,
        event: &str,
        key: &str,
        subject: &str,
        payload: Value,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The delivery made under a key, if one was.
    fn of(&self, scope: TenantScope, key: &str) -> impl Future<Output = laravel::Result<Option<Delivery>>> + Send;

    /// Whether the tenant has an accounting endpoint, and whether it is switched on.
    fn endpoint(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Endpoint>> + Send;

    /// Calls off what has not arrived under a key, because what it carries was replaced.
    fn cancel(&self, scope: TenantScope, key: &str) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// What `statutory` figures for a period, and who the people it taxes are.
pub trait Statutory: Send + Sync {
    /// Whether the tenant's periods carry BPJS, PPh 21 and THR.
    fn enabled(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn assess(&self, scope: TenantScope, request: &Request)
    -> impl Future<Output = laravel::Result<Assessment>> + Send;

    /// Each person's tax status and numbers in full, by employee.
    fn identities(
        &self,
        scope: TenantScope,
    ) -> impl Future<Output = laravel::Result<HashMap<u64, (Taxpayer, TaxIds)>>> + Send;

    /// What is kept of each person's tax besides their numbers, by employee.
    fn profiles(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashMap<u64, Profile>>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Payroll: PayrollRepository;
    type Cutoffs: CutoffRepository;
    type Records: Records;
    type Journal: Journal;
    type Claims: Claims;
    type Advances: Advances;
    type EarnedWages: EarnedWages;
    type Deliveries: Deliveries;
    type Statutory: Statutory;

    fn payroll(&self) -> &Self::Payroll;
    fn cutoffs(&self) -> &Self::Cutoffs;
    fn records(&self) -> &Self::Records;
    fn journal(&self) -> &Self::Journal;
    fn claims(&self) -> &Self::Claims;
    fn advances(&self) -> &Self::Advances;
    fn early_wages(&self) -> &Self::EarnedWages;
    fn deliveries(&self) -> &Self::Deliveries;
    fn statutory(&self) -> &Self::Statutory;
    fn organization(&self) -> &OrganizationPorts;
}
