//! Rows to what the domain works with.

use super::records;
use crate::domains::earned_wage::domain::{Policy, Withdrawal};

fn small(number: i32) -> u8 {
    u8::try_from(number).unwrap_or(u8::MAX)
}

impl From<records::EarnedWageSetting> for Policy {
    fn from(row: records::EarnedWageSetting) -> Self {
        Self {
            enabled: row.enabled,
            provider: row.provider,
            provider_url: row.provider_url,
            has_secret: row.provider_secret.is_some(),
            sandbox: row.sandbox_outcome,
            percent_cap: small(row.percent_cap),
            min_amount: row.min_amount,
            max_amount: row.max_amount,
            max_per_period: small(row.max_per_period),
            min_service_months: small(row.min_service_months),
            fee_kind: row.fee_kind,
            fee_value: row.fee_value,
            fee_bearer: row.fee_bearer,
            terms_text: row.terms_text,
            terms_version: u32::try_from(row.terms_version).unwrap_or(1),
            declared_by_sub: row.declared_by_sub,
            declared_at: row.declared_at,
            declaration_version: row.declaration_version,
        }
    }
}

impl From<records::EarnedWageWithdrawal> for Withdrawal {
    fn from(row: records::EarnedWageWithdrawal) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            period: row.period,
            requested_on: row.requested_on,
            amount: row.amount,
            fee: row.fee,
            fee_bearer: row.fee_bearer,
            status: row.status,
            repayment: row.repayment,
            cutoff_id: row.cutoff_id,
            reference: row.reference,
            client_key: row.client_key,
            provider: row.provider,
            provider_reference: row.provider_reference,
            attempts: u32::try_from(row.attempts).unwrap_or(0),
            last_error: row.last_error,
            terms_version: u32::try_from(row.terms_version).unwrap_or(1),
            requested_by_sub: row.requested_by_sub,
            settled_at: row.settled_at,
            closed_at: row.closed_at,
            note: row.note,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}
