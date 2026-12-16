//! What the cash advance pages are given.

use std::collections::HashMap;

use serde::Serialize;

use crate::domains::approvals::{ProgressView, Request};
use crate::domains::cash_advance::application::services::request_cash_advance::Line;
use crate::domains::cash_advance::domain::{AdvanceStatus, Installment, InstallmentStatus, Policy, payoff};
use crate::shared::tenancy;

#[derive(Serialize)]
pub struct InstallmentView {
    pub id: u64,
    pub number: u32,
    pub period: String,
    pub amount: i64,
    /// The share of `amount` that is principal, and the share that is interest.
    pub principal: i64,
    pub interest: i64,
    pub status: InstallmentStatus,
    pub note: Option<String>,
    /// A payroll period carries it.
    pub in_payroll: bool,
}

impl From<Installment> for InstallmentView {
    fn from(one: Installment) -> Self {
        Self {
            id: one.id,
            number: one.number,
            period: one.period,
            amount: one.amount,
            principal: one.principal,
            interest: one.interest,
            status: one.status,
            note: one.note,
            in_payroll: one.cutoff_id.is_some(),
        }
    }
}

#[derive(Serialize)]
pub struct AdvanceView {
    pub id: u64,
    pub who: String,
    pub principal: i64,
    pub tenor: u8,
    /// The yearly rate it was paid out at, in basis points, and what that comes to in all.
    pub interest_bps: u16,
    pub interest_total: i64,
    pub reason: String,
    pub status: AdvanceStatus,
    pub progress: Option<ProgressView>,
    pub disbursed_on: Option<String>,
    pub disbursed_ref: Option<String>,
    /// What has been taken back.
    pub taken: i64,
    /// What is still owed.
    pub remaining: i64,
    /// What paying it off today takes, and the interest of what is to come that it spares. Only while
    /// it is being taken back.
    pub payoff: Option<i64>,
    pub interest_spared: Option<i64>,
    pub installments: Vec<InstallmentView>,
}

impl AdvanceView {
    pub fn of(line: Line, names: &HashMap<u64, String>, approvals: &[Request]) -> Self {
        let taken = line
            .installments
            .iter()
            .filter(|one| matches!(one.status, InstallmentStatus::Deducted))
            .map(|one| one.amount)
            .sum();
        let remaining = line
            .installments
            .iter()
            .filter(|one| matches!(one.status, InstallmentStatus::Scheduled | InstallmentStatus::Failed))
            .map(|one| one.amount)
            .sum();
        let today = tenancy::today();
        let owed = (line.advance.status == AdvanceStatus::Active)
            .then(|| payoff(&line.installments, &format!("{:04}-{:02}", today.year(), today.month())));
        let advance = line.advance;

        Self {
            id: advance.id,
            who: names.get(&advance.employee_id).cloned().unwrap_or_default(),
            principal: advance.principal,
            tenor: advance.tenor,
            interest_bps: advance.interest_bps,
            interest_total: advance.interest_total,
            reason: advance.reason,
            status: advance.status,
            progress: approvals
                .iter()
                .find(|one| one.subject_id == advance.id)
                .map(ProgressView::from),
            disbursed_on: advance.disbursed_on.map(|day| day.to_string()),
            disbursed_ref: advance.disbursed_ref,
            taken,
            remaining,
            payoff: owed.map(|owed| owed.to_pay()),
            interest_spared: owed.map(|owed| owed.interest_waived),
            installments: line.installments.into_iter().map(InstallmentView::from).collect(),
        }
    }
}

#[derive(Serialize)]
pub struct PolicyView {
    pub ceiling_months: u8,
    pub max_tenor: u8,
    pub max_open: u8,
    pub min_service_months: u8,
    pub deduction_percent: u8,
    pub interest_bps_per_year: u16,
    pub max_interest_bps: u16,
}

impl From<Policy> for PolicyView {
    fn from(policy: Policy) -> Self {
        Self {
            ceiling_months: policy.ceiling_months,
            max_tenor: policy.max_tenor,
            max_open: policy.max_open,
            min_service_months: policy.min_service_months,
            deduction_percent: policy.deduction_percent,
            interest_bps_per_year: policy.interest_bps_per_year,
            max_interest_bps: policy.max_interest_bps,
        }
    }
}
