//! Money an employee spent for the company, and where the claim for it stands.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ClaimStatus {
    Pending,
    Approved,
    Rejected,
    Cancelled,
    Paid,
}

impl ClaimStatus {
    /// Claims that hold part of a limit: asked, agreed to, or already paid.
    pub const fn counts(self) -> bool {
        matches!(self, Self::Pending | Self::Approved | Self::Paid)
    }
}

#[derive(Clone, Debug)]
pub struct Claim {
    pub id: u64,
    pub employee_id: u64,
    pub category_id: u64,
    pub amount: i64,
    pub expense_date: Date,
    pub description: String,
    pub receipt_name: Option<String>,
    pub receipt_path: Option<String>,
    pub receipt_sha256: Option<String>,
    pub status: ClaimStatus,
    pub requested_by_sub: String,
    /// The payroll period that carries it, once locked into one.
    pub cutoff_id: Option<u64>,
    pub paid_at: Option<Timestamp>,
    pub paid_ref: Option<String>,
    /// What an approver agreed to pay, which may be less than `amount`. Nothing until one answers.
    pub approved_amount: Option<i64>,
    /// Why it is less than was asked.
    pub approval_note: Option<String>,
    pub created_at: Timestamp,
}

impl Claim {
    /// What the claim is worth to a limit, to payroll and to the books: what was agreed to once an
    /// approver has said, and what was asked until then.
    pub const fn worth(&self) -> i64 {
        match self.approved_amount {
            Some(agreed) => agreed,
            None => self.amount,
        }
    }
}
