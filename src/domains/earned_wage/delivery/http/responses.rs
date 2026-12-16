//! What the earned wage pages are given.

use std::collections::HashMap;

use serde::Serialize;

use crate::domains::earned_wage::application::services::report_exposure::{Exposure, Tally};
use crate::domains::earned_wage::application::services::request_withdrawal::Position;
use crate::domains::earned_wage::domain::{EarnedWageRefusal, Policy, Withdrawal, terms_lines};

#[derive(Serialize)]
pub struct PolicyView {
    pub enabled: bool,
    pub provider: &'static str,
    pub provider_url: Option<String>,
    /// That a secret is kept. It is never given back.
    pub has_secret: bool,
    pub sandbox: &'static str,
    pub percent_cap: u8,
    pub min_amount: i64,
    pub max_amount: i64,
    pub max_per_period: u8,
    pub min_service_months: u8,
    pub fee_kind: &'static str,
    pub fee_value: i64,
    pub fee_bearer: &'static str,
    pub terms_text: String,
    pub terms_version: u32,
    pub declared_at: Option<String>,
    pub declaration_version: Option<String>,
}

impl From<&Policy> for PolicyView {
    fn from(policy: &Policy) -> Self {
        Self {
            enabled: policy.enabled,
            provider: policy.provider.as_str(),
            provider_url: policy.provider_url.clone(),
            has_secret: policy.has_secret,
            sandbox: policy.sandbox.as_str(),
            percent_cap: policy.percent_cap,
            min_amount: policy.min_amount,
            max_amount: policy.max_amount,
            max_per_period: policy.max_per_period,
            min_service_months: policy.min_service_months,
            fee_kind: policy.fee_kind.as_str(),
            fee_value: policy.fee_value,
            fee_bearer: policy.fee_bearer.as_str(),
            terms_text: policy.terms_text.clone(),
            terms_version: policy.terms_version,
            declared_at: policy.declared_at.map(|at| at.to_string()),
            declaration_version: policy.declaration_version.clone(),
        }
    }
}

#[derive(Serialize)]
pub struct WithdrawalView {
    pub id: u64,
    pub period: String,
    pub requested_on: String,
    pub amount: i64,
    pub fee: i64,
    pub fee_bearer: &'static str,
    /// What pay takes back for it.
    pub owed: i64,
    pub status: &'static str,
    pub repayment: &'static str,
    pub provider: &'static str,
    pub provider_reference: Option<String>,
    pub last_error: Option<String>,
    pub note: Option<String>,
    pub who: Option<String>,
    pub number: Option<String>,
    pub needs_attention: bool,
    pub settled_at: Option<String>,
    pub created_at: String,
}

impl WithdrawalView {
    pub fn of(withdrawal: &Withdrawal, names: &HashMap<u64, (String, String)>) -> Self {
        let named = names.get(&withdrawal.employee_id);

        Self {
            id: withdrawal.id,
            period: withdrawal.period.clone(),
            requested_on: withdrawal.requested_on.to_string(),
            amount: withdrawal.amount,
            fee: withdrawal.fee,
            fee_bearer: withdrawal.fee_bearer.as_str(),
            owed: withdrawal.owed(),
            status: withdrawal.status.as_str(),
            repayment: withdrawal.repayment.as_str(),
            provider: withdrawal.provider.as_str(),
            provider_reference: withdrawal.provider_reference.clone(),
            last_error: withdrawal.last_error.clone(),
            note: withdrawal.note.clone(),
            who: named.map(|(_, name)| name.clone()),
            number: named.map(|(number, _)| number.clone()),
            needs_attention: withdrawal.needs_attention(),
            settled_at: withdrawal.settled_at.map(|at| at.to_string()),
            created_at: withdrawal.created_at.to_string(),
        }
    }
}

/// Why someone cannot draw, in words a person reads, or `None` when they can.
pub fn blocked_reason(refusal: EarnedWageRefusal) -> &'static str {
    match refusal {
        EarnedWageRefusal::NotEnabled => "Perusahaan belum mengaktifkan penarikan upah lebih awal.",
        EarnedWageRefusal::NoRecord => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.",
        EarnedWageRefusal::NotEligible => "Masa kerja Anda belum cukup untuk menarik upah lebih awal.",
        EarnedWageRefusal::NoWage => {
            "Gaji Anda belum tercatat, jadi upah yang sudah Anda hasilkan belum bisa dihitung. Hubungi HR."
        }
        _ => "Penarikan belum bisa dilakukan.",
    }
}

#[derive(Serialize)]
pub struct PositionView {
    pub policy: PolicyView,
    pub blocked: Option<&'static str>,
    pub period: Option<String>,
    pub earned: i64,
    pub installments: i64,
    pub statutory: i64,
    pub room: i64,
    pub available: i64,
    pub made_in_period: usize,
    pub consented: bool,
    pub history: Vec<WithdrawalView>,
}

impl From<&Position> for PositionView {
    fn from(position: &Position) -> Self {
        let standing = position.standing.as_ref();
        let named: HashMap<u64, (String, String)> = position
            .person
            .iter()
            .map(|person| (person.id, (person.number.clone(), person.name.clone())))
            .collect();

        Self {
            policy: PolicyView::from(&position.policy),
            blocked: position.blocked.map(blocked_reason),
            period: standing.map(|standing| standing.period.clone()),
            earned: standing.map_or(0, |standing| standing.earned),
            installments: standing.map_or(0, |standing| standing.installments),
            statutory: standing.map_or(0, |standing| standing.statutory),
            room: position.limit.map_or(0, |limit| limit.room),
            available: position.available,
            made_in_period: position.made_in_period,
            consented: position.consented,
            history: position
                .history
                .iter()
                .map(|one| WithdrawalView::of(one, &named))
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct TallyView {
    pub key: String,
    pub name: String,
    pub withdrawals: usize,
    pub owed: i64,
}

impl From<&Tally> for TallyView {
    fn from(tally: &Tally) -> Self {
        Self {
            key: tally.key.clone(),
            name: tally.name.clone(),
            withdrawals: tally.withdrawals,
            owed: tally.owed,
        }
    }
}

#[derive(Serialize)]
pub struct ExposureView {
    pub outstanding: i64,
    pub in_doubt: i64,
    pub failed_repayments: usize,
    pub by_period: Vec<TallyView>,
    pub by_employee: Vec<TallyView>,
    pub attention: Vec<WithdrawalView>,
}

impl From<&Exposure> for ExposureView {
    fn from(exposure: &Exposure) -> Self {
        Self {
            outstanding: exposure.outstanding,
            in_doubt: exposure.in_doubt,
            failed_repayments: exposure.failed_repayments,
            by_period: exposure.by_period.iter().map(TallyView::from).collect(),
            by_employee: exposure.by_employee.iter().map(TallyView::from).collect(),
            attention: exposure
                .attention
                .iter()
                .map(|one| WithdrawalView::of(one, &exposure.names))
                .collect(),
        }
    }
}

/// What a phone is told of a person's own withdrawal. Nothing of the provider, finance's notes, or
/// who else it concerns.
#[derive(Serialize)]
pub struct OwnWithdrawalView {
    pub id: u64,
    pub period: String,
    pub requested_on: String,
    pub amount: i64,
    pub fee: i64,
    pub fee_bearer: &'static str,
    /// What pay takes back for it.
    pub owed: i64,
    pub status: &'static str,
    pub repayment: &'static str,
    /// A fixed sentence about a refusal or a missing answer, when there is one.
    pub message: Option<String>,
    pub settled_at: Option<String>,
    pub created_at: String,
}

impl From<&Withdrawal> for OwnWithdrawalView {
    fn from(withdrawal: &Withdrawal) -> Self {
        Self {
            id: withdrawal.id,
            period: withdrawal.period.clone(),
            requested_on: withdrawal.requested_on.to_string(),
            amount: withdrawal.amount,
            fee: withdrawal.fee,
            fee_bearer: withdrawal.fee_bearer.as_str(),
            owed: withdrawal.owed(),
            status: withdrawal.status.as_str(),
            repayment: withdrawal.repayment.as_str(),
            message: withdrawal.last_error.clone(),
            settled_at: withdrawal.settled_at.map(|at| at.to_string()),
            created_at: withdrawal.created_at.to_string(),
        }
    }
}

/// The terms a person agrees to, in the version in force.
#[derive(Serialize)]
pub struct TermsView {
    pub version: u32,
    pub percent_cap: u8,
    pub min_amount: i64,
    pub max_amount: i64,
    pub max_per_period: u8,
    pub min_service_months: u8,
    pub fee_kind: &'static str,
    pub fee_value: i64,
    pub fee_bearer: &'static str,
    /// What the company adds, if anything.
    pub text: String,
    /// The terms in words, as a person reads them before agreeing.
    pub lines: Vec<String>,
}

impl From<&Policy> for TermsView {
    fn from(policy: &Policy) -> Self {
        Self {
            version: policy.terms_version,
            percent_cap: policy.percent_cap,
            min_amount: policy.min_amount,
            max_amount: policy.max_amount,
            max_per_period: policy.max_per_period,
            min_service_months: policy.min_service_months,
            fee_kind: policy.fee_kind.as_str(),
            fee_value: policy.fee_value,
            fee_bearer: policy.fee_bearer.as_str(),
            text: policy.terms_text.clone(),
            lines: terms_lines(policy),
        }
    }
}

#[derive(Serialize)]
pub struct Blocked {
    pub code: &'static str,
    pub message: &'static str,
}

fn blocked_code(refusal: EarnedWageRefusal) -> &'static str {
    match refusal {
        EarnedWageRefusal::NotEnabled => "not_enabled",
        EarnedWageRefusal::NoRecord => "no_record",
        EarnedWageRefusal::NotEligible => "not_eligible",
        EarnedWageRefusal::NoWage => "no_wage",
        _ => "blocked",
    }
}

/// Where a person's own earned wage stands, for the phone.
#[derive(Serialize)]
pub struct OwnPositionView {
    /// The account is linked to an employee record that still works here.
    pub linked: bool,
    pub enabled: bool,
    pub blocked: Option<Blocked>,
    pub period: Option<String>,
    pub earned: i64,
    pub installments: i64,
    pub statutory: i64,
    pub room: i64,
    /// The most they may ask for now, the fee counted.
    pub available: i64,
    pub made_in_period: usize,
    pub consented: bool,
    pub terms: TermsView,
    pub withdrawals: Vec<OwnWithdrawalView>,
}

impl From<&Position> for OwnPositionView {
    fn from(position: &Position) -> Self {
        let standing = position.standing.as_ref();

        Self {
            linked: position.person.is_some(),
            enabled: position.policy.enabled,
            blocked: position.blocked.map(|refusal| Blocked {
                code: blocked_code(refusal),
                message: blocked_reason(refusal),
            }),
            period: standing.map(|standing| standing.period.clone()),
            earned: standing.map_or(0, |standing| standing.earned),
            installments: standing.map_or(0, |standing| standing.installments),
            statutory: standing.map_or(0, |standing| standing.statutory),
            room: position.limit.map_or(0, |limit| limit.room),
            available: position.available,
            made_in_period: position.made_in_period,
            consented: position.consented,
            terms: TermsView::from(&position.policy),
            withdrawals: position.history.iter().map(OwnWithdrawalView::from).collect(),
        }
    }
}
