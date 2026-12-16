//! On what terms a tenant lets its employees draw wages they have earned but not been paid, and
//! with whom. Without a saved row nothing is on.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// What the person who switches earned wage access on says is true. A new wording is a new version.
pub const DECLARATION: &str = "hrms.earned_wage.declaration.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FeeKind {
    None,
    /// A fixed number of rupiah each withdrawal.
    Fixed,
    /// Basis points of the withdrawal.
    Percent,
}

impl FeeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fixed => "fixed",
            Self::Percent => "percent",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Self::None),
            "fixed" => Some(Self::Fixed),
            "percent" => Some(Self::Percent),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FeeBearer {
    Employee,
    Company,
}

impl FeeBearer {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Employee => "employee",
            Self::Company => "company",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "employee" => Some(Self::Employee),
            "company" => Some(Self::Company),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    /// Answers by itself, for trying the feature out. No money moves.
    Sandbox,
    /// A provider of the company's own, on the contract in the task's README.
    HttpV1,
}

impl ProviderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sandbox => "sandbox",
            Self::HttpV1 => "http_v1",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "sandbox" => Some(Self::Sandbox),
            "http_v1" => Some(Self::HttpV1),
            _ => None,
        }
    }
}

/// What the sandbox answers to a withdrawal, so that each way one goes can be seen and tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Sandbox {
    Paid,
    Failed,
    /// No answer, which is not a refusal: the money may have gone.
    Unknown,
}

impl Sandbox {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Paid => "paid",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "paid" => Some(Self::Paid),
            "failed" => Some(Self::Failed),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

/// The tenant's terms and switch. The secret of the provider is not here: once saved it is only read
/// to sign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    pub enabled: bool,
    pub provider: ProviderKind,
    pub provider_url: Option<String>,
    pub has_secret: bool,
    pub sandbox: Sandbox,
    /// The most of the wages earned so far that may be drawn, in percent.
    pub percent_cap: u8,
    pub min_amount: i64,
    pub max_amount: i64,
    /// How many withdrawals one person may make in one pay period.
    pub max_per_period: u8,
    pub min_service_months: u8,
    pub fee_kind: FeeKind,
    /// Rupiah for a fixed fee, basis points for a percent one.
    pub fee_value: i64,
    pub fee_bearer: FeeBearer,
    /// What the company adds to the terms an employee agrees to.
    pub terms_text: String,
    /// Goes up when what an employee agreed to is no longer what holds.
    pub terms_version: u32,
    pub declared_by_sub: Option<String>,
    pub declared_at: Option<Timestamp>,
    pub declaration_version: Option<String>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: ProviderKind::Sandbox,
            provider_url: None,
            has_secret: false,
            sandbox: Sandbox::Paid,
            percent_cap: 50,
            min_amount: 100_000,
            max_amount: 2_000_000,
            max_per_period: 2,
            min_service_months: 1,
            fee_kind: FeeKind::None,
            fee_value: 0,
            fee_bearer: FeeBearer::Employee,
            terms_text: String::new(),
            terms_version: 1,
            declared_by_sub: None,
            declared_at: None,
            declaration_version: None,
        }
    }
}

impl Policy {
    /// Whether what an employee agrees to differs between these two: everything the terms say (the
    /// cap, the smallest and largest sum, how many in a period, how long one must have worked, the
    /// fee and who bears it) and the company's own words. The switch, the provider and its address
    /// are not in the terms.
    pub fn changes_terms(&self, other: &Self) -> bool {
        self.percent_cap != other.percent_cap
            || self.min_amount != other.min_amount
            || self.max_amount != other.max_amount
            || self.max_per_period != other.max_per_period
            || self.min_service_months != other.min_service_months
            || self.fee_kind != other.fee_kind
            || self.fee_value != other.fee_value
            || self.fee_bearer != other.fee_bearer
            || self.terms_text.trim() != other.terms_text.trim()
    }
}
