//! What a use case is asked to do.

use crate::domains::earned_wage::domain::{FeeBearer, FeeKind, ProviderKind, Sandbox};

/// The terms and the switch, as the page sends them. No secret keeps the one already saved.
#[derive(Clone, Debug)]
pub struct PolicyCommand {
    pub enabled: bool,
    pub provider: ProviderKind,
    pub provider_url: Option<String>,
    pub secret: Option<String>,
    pub sandbox: Sandbox,
    pub percent_cap: u8,
    pub min_amount: i64,
    pub max_amount: i64,
    pub max_per_period: u8,
    pub min_service_months: u8,
    pub fee_kind: FeeKind,
    pub fee_value: i64,
    pub fee_bearer: FeeBearer,
    pub terms_text: String,
    /// The person says the company holds the licence and the agreement with the provider.
    pub declared: bool,
}

/// A withdrawal as it is asked for. The key is made by the page when it opens, so that sending the
/// same form twice asks once.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub amount: i64,
    pub client_key: String,
}

/// What finance has found out about a payment that was not known, outside the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Paid,
    NotPaid,
}
