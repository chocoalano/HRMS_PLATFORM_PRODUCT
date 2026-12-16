//! The rows of the earned wage tables. Only the repository reads and writes them.

use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::earned_wage::domain::{FeeBearer, FeeKind, ProviderKind, Repayment, Sandbox, WithdrawalStatus};

#[model(table = "earned_wage_settings")]
pub struct EarnedWageSetting {
    pub id: u64,
    pub tenant_id: u64,
    pub enabled: bool,
    pub provider: ProviderKind,
    pub provider_url: Option<String>,
    /// Sealed with the application's key; nothing serialises it.
    #[serde(skip)]
    pub provider_secret: Option<Encrypted<String>>,
    pub sandbox_outcome: Sandbox,
    pub percent_cap: i32,
    pub min_amount: i64,
    pub max_amount: i64,
    pub max_per_period: i32,
    pub min_service_months: i32,
    pub fee_kind: FeeKind,
    pub fee_value: i64,
    pub fee_bearer: FeeBearer,
    pub terms_text: String,
    pub terms_version: i32,
    pub declared_by_sub: Option<String>,
    pub declared_at: Option<Timestamp>,
    pub declaration_version: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "earned_wage_consents")]
pub struct EarnedWageConsent {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub terms_version: i32,
    pub accepted_by_sub: String,
    pub accepted_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "earned_wage_withdrawals")]
pub struct EarnedWageWithdrawal {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub period: String,
    pub requested_on: Date,
    pub amount: i64,
    pub fee: i64,
    pub fee_bearer: FeeBearer,
    pub status: WithdrawalStatus,
    pub repayment: Repayment,
    pub cutoff_id: Option<u64>,
    pub reference: String,
    pub client_key: String,
    pub provider: ProviderKind,
    pub provider_reference: Option<String>,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub terms_version: i32,
    pub requested_by_sub: String,
    pub settled_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    pub closed_by_sub: Option<String>,
    pub note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
