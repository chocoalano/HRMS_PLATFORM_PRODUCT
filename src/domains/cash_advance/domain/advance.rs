//! A sum lent to an employee, and the installments that take it back.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AdvanceStatus {
    Pending,
    Approved,
    Rejected,
    Cancelled,
    /// Paid out, and being taken back.
    Active,
    Settled,
}

impl AdvanceStatus {
    /// Advances that count against how many one person may have open.
    pub const fn is_open(self) -> bool {
        matches!(self, Self::Pending | Self::Approved | Self::Active)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum InstallmentStatus {
    Scheduled,
    Deducted,
    /// The pay could not carry it; finance decides what becomes of it.
    Failed,
    Waived,
    /// Paid off early with the rest of the advance.
    Settled,
}

#[derive(Clone, Debug)]
pub struct Advance {
    pub id: u64,
    pub employee_id: u64,
    pub principal: i64,
    pub tenor: u8,
    /// The flat yearly rate in basis points, which is kept as it stood when the money was paid out.
    pub interest_bps: u16,
    /// What that rate comes to over the tenor. Nothing until it is paid out.
    pub interest_total: i64,
    pub reason: String,
    pub status: AdvanceStatus,
    pub requested_by_sub: String,
    pub disbursed_on: Option<Date>,
    pub disbursed_ref: Option<String>,
    pub settled_on: Option<Date>,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installment {
    pub id: u64,
    pub advance_id: u64,
    pub number: u32,
    /// `YYYY-MM`: the payroll month that takes it.
    pub period: String,
    /// What the pay is asked for: `principal` and `interest` together.
    pub amount: i64,
    pub principal: i64,
    pub interest: i64,
    pub status: InstallmentStatus,
    /// The payroll period that carries it.
    pub cutoff_id: Option<u64>,
    pub note: Option<String>,
}

/// One installment of a schedule that is about to be kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub number: u32,
    pub period: String,
    pub principal: i64,
    pub interest: i64,
}

impl Planned {
    pub const fn amount(&self) -> i64 {
        self.principal + self.interest
    }
}

/// What it takes to pay an advance off at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Payoff {
    /// What is left of the principal.
    pub principal: i64,
    /// Interest of the installments that have fallen due.
    pub interest_due: i64,
    /// Interest of the installments to come, which is not asked.
    pub interest_waived: i64,
}

impl Payoff {
    pub const fn to_pay(&self) -> i64 {
        self.principal + self.interest_due
    }
}

/// What is kept when an advance is paid out.
#[derive(Clone, Debug)]
pub struct Payout {
    pub on: Date,
    pub reference: String,
    pub by_sub: String,
    /// The rate the terms held that day, which stays the advance's own from then on.
    pub interest_bps: u16,
    pub interest_total: i64,
}
