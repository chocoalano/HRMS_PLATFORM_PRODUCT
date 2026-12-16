//! What a period pays, line by line, with where each amount came from; and what finance was given.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotState {
    /// Composed, and composed again when asked.
    Draft,
    /// Locked with its period; its lines are never changed.
    Final,
    /// Replaced when the period was opened again; kept as it was.
    Superseded,
}

/// What a line is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Component {
    BasePay,
    UnpaidLeave,
    Overtime,
    Reimbursement,
    CashAdvance,
    /// What the employee pays to BPJS, one line for each contribution. Negative.
    Bpjs,
    /// PPh 21 taken from the pay; positive when the year's last month gives back.
    Pph21,
    /// The holiday allowance.
    Thr,
    /// What the employer pays to BPJS. It changes no pay: the amount is nothing and the employer's
    /// share is in `memo`.
    EmployerContribution,
    /// The PPh 21 of someone whose tax the company pays, given back so that the pay is whole.
    TaxBorne,
    /// What the employee drew early through earned wage access, taken back. Negative.
    Ewa,
    /// The PPh 21 the company pays on someone's behalf, counted as their pay too (a gross up):
    /// equal to the tax, so that what the person takes home is what was agreed. Taxable.
    TaxAllowance,
    /// What a person without NPWP or NIK pays on top of PPh 21: 20% of it (UU PPh article 21(5a)).
    /// Negative, taken from the pay.
    Pph21Surcharge,
    /// PPh 26 on a non-resident, final, taken from the pay. Negative.
    Pph26,
    /// The benefit of a loan at less than the company's cost of fund, taxed though it is not paid:
    /// the amount is nothing and the benefit is in `memo`.
    LoanBenefit,
}

impl Component {
    pub const ALL: [Self; 15] = [
        Self::BasePay,
        Self::UnpaidLeave,
        Self::Overtime,
        Self::Reimbursement,
        Self::CashAdvance,
        Self::Bpjs,
        Self::Pph21,
        Self::Thr,
        Self::EmployerContribution,
        Self::TaxBorne,
        Self::Ewa,
        Self::TaxAllowance,
        Self::Pph21Surcharge,
        Self::Pph26,
        Self::LoanBenefit,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BasePay => "base_pay",
            Self::UnpaidLeave => "unpaid_leave",
            Self::Overtime => "overtime",
            Self::Reimbursement => "reimbursement",
            Self::CashAdvance => "cash_advance",
            Self::Bpjs => "bpjs",
            Self::Pph21 => "pph21",
            Self::Thr => "thr",
            Self::EmployerContribution => "employer_contribution",
            Self::TaxBorne => "tax_borne",
            Self::Ewa => "ewa",
            Self::TaxAllowance => "tax_allowance",
            Self::Pph21Surcharge => "pph21_surcharge",
            Self::Pph26 => "pph26",
            Self::LoanBenefit => "loan_benefit",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub id: u64,
    pub cutoff_id: u64,
    pub version: u32,
    pub state: SnapshotState,
    /// Which rules figured it, so that a later change of rules does not rewrite what was paid.
    pub rule_version: String,
    /// Everything it pays, deductions taken out.
    pub total: i64,
}

/// One amount of one person. Deductions are negative.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: u64,
    pub employee_id: u64,
    pub employee_number: String,
    pub employee_name: String,
    pub component: Component,
    pub amount: i64,
    /// What it came from: `salary`, `leave`, `overtime`, `reimbursement_claim`,
    /// `cash_advance_installment`, `earned_wage_withdrawal`.
    pub source_type: String,
    pub source_id: Option<u64>,
    /// Noted for whoever figures the tax; nothing here is taxed.
    pub taxable: bool,
    pub detail: String,
    /// What the employer pays alongside, for a line that does not move the pay.
    pub memo: i64,
    /// The rate rows and the figures the amount was worked out from, kept as they were.
    pub basis: Option<Value>,
}

/// What finance was given for a period, once for each version of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Export {
    pub id: u64,
    pub cutoff_id: u64,
    pub version: u32,
    pub idempotency_key: String,
    pub contract: String,
    pub checksum: String,
    pub payload: Value,
    pub created_by_sub: String,
    pub acknowledged_ref: Option<String>,
    pub acknowledged_total: Option<i64>,
    pub acknowledged_by_sub: Option<String>,
    pub acknowledged_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ExceptionKind {
    /// An installment the pay could not carry.
    DeductionFailed,
    /// Finance received another total than the snapshot's.
    ExportMismatch,
    /// The accounting system did not take the hand-over, however often it was sent.
    DeliveryFailed,
    /// A withdrawal of earned wage the pay could not take back.
    EwaDeductionFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ExceptionStatus {
    Open,
    Resolved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exception {
    pub id: u64,
    pub cutoff_id: u64,
    pub kind: ExceptionKind,
    /// The installment or the withdrawal, for a failed deduction.
    pub subject_id: Option<u64>,
    pub employee_id: Option<u64>,
    pub amount: i64,
    pub status: ExceptionStatus,
    pub note: Option<String>,
    pub resolved_by_sub: Option<String>,
    pub resolved_at: Option<Timestamp>,
    /// When it was opened. Not given when an exception is made: the database says.
    pub opened_at: Option<Timestamp>,
}

/// What finance decides about an exception.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// Move the installment to the end of the schedule.
    Postpone,
    /// Forgive the installment, with a reason.
    Waive,
    /// Note that a mismatch is explained; the period is acknowledged with the right total.
    Dismiss,
}
