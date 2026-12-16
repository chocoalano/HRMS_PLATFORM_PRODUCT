//! A sum drawn against wages already earned, and where it stands.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::{FeeBearer, ProviderKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalStatus {
    /// Made, and not yet answered: the provider has it or is about to.
    Requested,
    Paid,
    /// The provider refused, or it was never sent. No money went.
    Failed,
    /// No answer. The money may have gone, so it is asked after, never sent again blindly.
    Unknown,
}

impl WithdrawalStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Paid => "paid",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }
}

/// How a paid withdrawal is taken back out of pay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Repayment {
    /// Waiting for a payroll period to take it.
    Open,
    /// A locked period carries it.
    Carried,
    /// An acknowledged period took it.
    Deducted,
    /// The pay of a period could not carry it; finance decides.
    Failed,
    /// Forgiven, with a reason.
    Waived,
}

impl Repayment {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Carried => "carried",
            Self::Deducted => "deducted",
            Self::Failed => "failed",
            Self::Waived => "waived",
        }
    }

    /// Still to be taken back out of pay.
    pub const fn owes(self) -> bool {
        matches!(self, Self::Open | Self::Carried | Self::Failed)
    }
}

#[derive(Clone, Debug)]
pub struct Withdrawal {
    pub id: u64,
    pub employee_id: u64,
    /// The pay period (`YYYY-MM`) it was drawn in, which takes it back.
    pub period: String,
    pub requested_on: Date,
    pub amount: i64,
    /// What the provider charges, kept as it was when the withdrawal was made.
    pub fee: i64,
    pub fee_bearer: FeeBearer,
    pub status: WithdrawalStatus,
    pub repayment: Repayment,
    pub cutoff_id: Option<u64>,
    /// The key the provider is called under: one withdrawal is never sent twice under it.
    pub reference: String,
    pub client_key: String,
    pub provider: ProviderKind,
    pub provider_reference: Option<String>,
    /// How many times it was handed to the provider.
    pub attempts: u32,
    pub last_error: Option<String>,
    pub terms_version: u32,
    pub requested_by_sub: String,
    pub settled_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    pub note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Withdrawal {
    /// What pay takes back: the sum, and the fee when the employee bears it.
    pub const fn owed(&self) -> i64 {
        match self.fee_bearer {
            FeeBearer::Employee => self.amount + self.fee,
            FeeBearer::Company => self.amount,
        }
    }

    /// Money that may have left and has not come back: paid and not yet taken, or not known.
    pub const fn exposed(&self) -> bool {
        match self.status {
            WithdrawalStatus::Paid => self.repayment.owes(),
            WithdrawalStatus::Requested | WithdrawalStatus::Unknown => true,
            WithdrawalStatus::Failed => false,
        }
    }

    /// Whether it counts against what one may still draw in its period.
    pub const fn holds_room(&self) -> bool {
        match self.status {
            WithdrawalStatus::Failed => false,
            _ => !matches!(self.repayment, Repayment::Waived),
        }
    }

    /// Waiting for a person at finance: it failed or is not known, and nobody has looked.
    pub const fn needs_attention(&self) -> bool {
        matches!(self.status, WithdrawalStatus::Failed | WithdrawalStatus::Unknown) && self.closed_at.is_none()
    }
}
