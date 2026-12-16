//! Rows to what the domain works with.

use super::records;
use crate::domains::cash_advance::domain::{Advance, Installment, Policy};

fn small(number: i32) -> u8 {
    u8::try_from(number).unwrap_or(u8::MAX)
}

fn rate(number: i32) -> u16 {
    u16::try_from(number).unwrap_or(u16::MAX)
}

impl From<records::CashAdvancePolicy> for Policy {
    fn from(row: records::CashAdvancePolicy) -> Self {
        Self {
            ceiling_months: small(row.ceiling_months),
            max_tenor: small(row.max_tenor),
            max_open: small(row.max_open),
            min_service_months: small(row.min_service_months),
            deduction_percent: small(row.deduction_percent),
            interest_bps_per_year: rate(row.interest_bps_per_year),
            max_interest_bps: rate(row.max_interest_bps),
        }
    }
}

impl From<records::CashAdvance> for Advance {
    fn from(row: records::CashAdvance) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            principal: row.principal,
            tenor: small(row.tenor),
            interest_bps: rate(row.interest_bps),
            interest_total: row.interest_total,
            reason: row.reason,
            status: row.status,
            requested_by_sub: row.requested_by_sub,
            disbursed_on: row.disbursed_on,
            disbursed_ref: row.disbursed_ref,
            settled_on: row.settled_on,
            created_at: row.created_at,
        }
    }
}

impl From<records::CashAdvanceInstallment> for Installment {
    fn from(row: records::CashAdvanceInstallment) -> Self {
        Self {
            id: row.id,
            advance_id: row.advance_id,
            number: u32::try_from(row.number).unwrap_or(0),
            period: row.period,
            amount: row.amount,
            principal: row.principal_part,
            interest: row.interest_part,
            status: row.status,
            cutoff_id: row.cutoff_id,
            note: row.note,
        }
    }
}
