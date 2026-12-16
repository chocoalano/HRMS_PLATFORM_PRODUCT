//! What BPJS, THR and PPh 21 come to for one person in one period, from what payroll knows of
//! them. Nothing here reads or writes anything.

use std::collections::HashSet;

use laravel::time::civil::Date;
use serde_json::Value;

use super::ThrEvent;
use super::policies::{
    Contribution, ContributionKind, LoanBenefit, Taxable, Ytd, art26, contributions, gross_up, loan_benefit, pph21,
    surcharge, thr,
};
use super::profile::Residency;
use super::rates::{Missing, RateKind, RateSet};

/// What payroll tells of one person's period.
#[derive(Clone, Debug)]
pub struct Worker {
    pub employee_id: u64,
    pub joined_on: Option<Date>,
    /// The first day no longer employed.
    pub left_on: Option<Date>,
    /// Basic wage and fixed allowances in force: what BPJS and THR are figured on.
    pub wage: i64,
    /// Base pay less unpaid leave, plus overtime.
    pub pay: i64,
    /// Claims paid in the period that are taxed.
    pub taxable_extra: i64,
    /// Everything paid in cash in the period before any deduction of this module.
    pub cash: i64,
    /// What the periods before this one in the year took and earned.
    pub before: Ytd,
    /// What the person owes the company on loans, for a loan at less than the company's cost.
    pub lent: Lent,
}

/// What a person owes the company on its loans to them in a period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lent {
    /// The principal still owed at the start of the period, over every loan being repaid.
    pub opening: i64,
    /// The interest the person paid in the period, taken from the pay.
    pub interest: i64,
}

/// The month the tax is for.
#[derive(Clone, Copy, Debug)]
pub struct Month {
    pub year: i16,
    pub number: u8,
    /// The last day of the period's days.
    pub to: Date,
}

/// What of the module's own records a person has.
#[derive(Clone, Debug, Default)]
pub struct Kept {
    pub status: Option<String>,
    pub left_out: HashSet<ContributionKind>,
    pub tax_borne: bool,
    /// With `tax_borne`: the tax is pay too, so that the net is what was agreed.
    pub gross_up: bool,
    pub residency: Residency,
    /// See [`super::Profile`].
    pub domestic_from: Option<Date>,
    pub domestic_until: Option<Date>,
    /// Neither an NPWP nor a NIK is kept for the person (UU PPh article 21(5a)).
    pub no_tax_id: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holiday {
    pub event_id: u64,
    pub name: String,
    pub holiday_on: Date,
    pub amount: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tax {
    /// Taken from the pay; negative when the year ends with less tax than was taken.
    pub amount: i64,
    pub gross: i64,
    pub pension: i64,
    /// The last period of the year, so that the year's tax is settled.
    pub last: bool,
    /// The figures behind it, kept on its line.
    pub working: Value,
    pub rates: Vec<Value>,
    /// PPh 26 on a non-resident, final, in place of PPh 21.
    pub art26: bool,
    /// What a person without NPWP or NIK owes on top (UU PPh article 21(5a)); zero otherwise. Not in
    /// `amount`.
    pub surcharge: i64,
    /// The row it was figured with.
    pub surcharge_rate: Option<Value>,
}

/// What stands in the way of figuring a person's tax.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blocked {
    /// A gross up of someone without NPWP or NIK: the tax and the surcharge on it both grow with the
    /// allowance, and no regulation says how the two go together.
    GrossUpWithoutTaxId,
    /// The allowance did not settle, the tax stepping over it in the monthly table.
    GrossUpUnsolved,
    /// A gross up of PPh 26.
    GrossUpForeign,
}

/// What is worth telling the person who checks the period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Note {
    /// Taxed as a non-resident: PPh 26, 20%, final. Treaty rates and the other cases are not figured.
    ForeignTax,
    /// The person became a domestic taxpayer in the year: PPh 26 paid before may be credited
    /// (PMK 168/2023 article 14(3)), which is not figured.
    CreditNotFigured,
    /// The tax is borne and not grossed up, though PMK 168/2023 counts it as income.
    BorneNotIncome,
    /// A gross up in the month that settles the year, for which the regulation gives no example.
    GrossUpSettling,
    /// A surcharge for a person without an NPWP or NIK was figured.
    Surcharged,
    /// The person had a loan at less than the company's cost, so its benefit was taxed.
    LoanBenefit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub employee_id: u64,
    pub contributions: Vec<Contribution>,
    pub holidays: Vec<Holiday>,
    pub tax: Option<Tax>,
    pub tax_borne: bool,
    /// The tax allowance of a gross up: the tax itself, which is pay; zero without one.
    pub allowance: i64,
    pub gross_up: bool,
    /// The benefit of a loan, taxed though it is not paid.
    pub loan_benefit: Option<LoanBenefit>,
    pub missing: Vec<Missing>,
    pub blocked: Vec<Blocked>,
    pub notes: Vec<Note>,
}

impl Outcome {
    pub fn employee_bpjs(&self) -> i64 {
        self.contributions.iter().map(|one| one.employee).sum()
    }

    pub fn thr(&self) -> i64 {
        self.holidays.iter().map(|one| one.amount).sum()
    }

    /// What this module adds to the person's pay: THR, less their BPJS share and the tax that is
    /// theirs to pay, plus the allowance that pays it back in a gross up.
    pub fn effect(&self) -> i64 {
        let tax = match (&self.tax, self.tax_borne && !self.gross_up) {
            (Some(tax), false) => tax.amount + tax.surcharge,
            _ => 0,
        };

        self.thr() - self.employee_bpjs() - tax + self.allowance
    }
}

/// Whether the year's tax is settled in this period: December, or the month the person stops, or
/// the month they stop being a domestic taxpayer.
pub fn is_last(worker: &Worker, month: Month) -> bool {
    month.number == 12
        || worker
            .left_on
            .is_some_and(|left| month.to.tomorrow().is_ok_and(|after| left <= after))
}

/// The same, for a person who is not a domestic taxpayer for the whole year.
fn is_last_of(worker: &Worker, kept: &Kept, month: Month) -> bool {
    is_last(worker, month)
        || kept.domestic_until.is_some_and(|until| {
            until.year() == month.year && u8::try_from(until.month()).is_ok_and(|m| m == month.number)
        })
}

/// Where the person stands in the year as a taxpayer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// A domestic taxpayer in this month, for this many months of the year.
    Domestic(u32),
    /// Not one in this month: before they became one or after they ceased, or marked a non-resident.
    Foreign,
}

fn month_in_year(date: Date, year: i16) -> Option<u32> {
    (date.year() == year).then(|| u32::try_from(date.month()).unwrap_or(1))
}

fn standing(kept: &Kept, month: Month) -> Standing {
    if kept.residency == Residency::Foreign {
        return Standing::Foreign;
    }
    let first = kept
        .domestic_from
        .and_then(|from| month_in_year(from, month.year))
        .unwrap_or(1);
    let last = kept
        .domestic_until
        .and_then(|until| month_in_year(until, month.year))
        .unwrap_or(12);
    let this = u32::from(month.number);
    if this < first || this > last {
        return Standing::Foreign;
    }

    Standing::Domestic((last + 1).saturating_sub(first).clamp(1, 12))
}

/// The months of the year the person worked, this one included.
fn months_worked(worker: &Worker, month: Month) -> u32 {
    let first = worker
        .joined_on
        .filter(|joined| joined.year() == month.year)
        .map_or(1, |joined| u32::from(joined.month().unsigned_abs()));

    (u32::from(month.number) + 1).saturating_sub(first).clamp(1, 12)
}

pub fn assess(
    rates: &RateSet,
    risk_class: u8,
    month: Month,
    events: &[ThrEvent],
    worker: &Worker,
    kept: &Kept,
) -> Outcome {
    let mut outcome = Outcome {
        employee_id: worker.employee_id,
        tax_borne: kept.tax_borne,
        gross_up: kept.tax_borne && kept.gross_up,
        ..Outcome::default()
    };
    match contributions(rates, worker.wage, risk_class, &kept.left_out) {
        Ok(found) => outcome.contributions = found,
        Err(missing) => outcome.missing.push(missing),
    }
    if let Some(joined) = worker.joined_on {
        outcome.holidays = events
            .iter()
            .map(|event| Holiday {
                event_id: event.id,
                name: event.name.clone(),
                holiday_on: event.holiday_on,
                amount: thr(worker.wage, joined, event.holiday_on),
            })
            .filter(|holiday| holiday.amount > 0)
            .collect();
    }
    let standing = standing(kept, month);
    if standing == Standing::Foreign {
        return foreign(rates, worker, kept, outcome);
    }
    let Some(status) = kept.status.as_deref() else {
        return outcome;
    };
    if !outcome.missing.is_empty() {
        return outcome;
    }
    // PMK 168/2023 article 5(3): what the employer pays for JKK, JKM and BPJS Kesehatan is income;
    // what it pays for JHT and JP is not (article 7).
    let employer_income: i64 = outcome
        .contributions
        .iter()
        .filter(|one| {
            matches!(
                one.kind,
                ContributionKind::Health | ContributionKind::Jkk | ContributionKind::Jkm
            )
        })
        .map(|one| one.employer)
        .sum();
    let pension: i64 = outcome
        .contributions
        .iter()
        .filter(|one| matches!(one.kind, ContributionKind::Jht | ContributionKind::Jp))
        .map(|one| one.employee)
        .sum();
    outcome.loan_benefit = loan_benefit(rates, worker.lent.opening, worker.lent.interest);
    if outcome.loan_benefit.is_some() {
        outcome.notes.push(Note::LoanBenefit);
    }
    let benefit = outcome.loan_benefit.as_ref().map_or(0, |one| one.benefit);
    let gross = worker.pay + worker.taxable_extra + outcome.thr() + employer_income + benefit;
    let Standing::Domestic(subject_months) = standing else {
        return outcome;
    };
    let last = is_last_of(worker, kept, month);
    let input = Taxable {
        status,
        gross,
        pension,
        months: months_worked(worker, month),
        last,
        before: worker.before,
        subject_months,
    };
    if kept
        .domestic_from
        .is_some_and(|from| from.year() == month.year && from.month() > 1)
    {
        outcome.notes.push(Note::CreditNotFigured);
    }
    if outcome.gross_up {
        if kept.no_tax_id && rates.plain(RateKind::NoTaxIdSurcharge, "-").is_ok() {
            outcome.blocked.push(Blocked::GrossUpWithoutTaxId);
            return outcome;
        }
        return grossed_up(rates, outcome, &input);
    }
    if kept.tax_borne {
        outcome.notes.push(Note::BorneNotIncome);
    }
    match pph21(rates, &input) {
        Ok(figured) => {
            let mut tax = Tax {
                amount: figured.tax,
                gross,
                pension,
                last: input.last,
                working: figured.working(&input),
                rates: figured.rates,
                art26: false,
                surcharge: 0,
                surcharge_rate: None,
            };
            if kept.no_tax_id
                && let Ok(row) = rates.plain(RateKind::NoTaxIdSurcharge, "-")
            {
                tax.surcharge = surcharge(tax.amount, row.value);
                tax.surcharge_rate = Some(row.reference());
                outcome.notes.push(Note::Surcharged);
            }
            outcome.tax = Some(tax);
        }
        Err(missing) => outcome.missing.push(missing),
    }

    outcome
}

/// A gross up: the allowance that is the tax on the pay with the allowance in it (PMK 168/2023
/// appendix I.4, Tuan G). BPJS stays as it was, figured on the wage alone.
fn grossed_up(rates: &RateSet, mut outcome: Outcome, input: &Taxable<'_>) -> Outcome {
    let found = gross_up(input.gross, |gross| {
        pph21(rates, &Taxable { gross, ..*input }).map(|figured| figured.tax)
    });
    let allowance = match found {
        Ok(Some(allowance)) => allowance,
        Ok(None) => {
            outcome.blocked.push(Blocked::GrossUpUnsolved);
            return outcome;
        }
        Err(missing) => {
            outcome.missing.push(missing);
            return outcome;
        }
    };
    let counted = Taxable {
        gross: input.gross + allowance,
        ..*input
    };
    match pph21(rates, &counted) {
        Ok(figured) => {
            let mut working = figured.working(&counted);
            if let Some(object) = working.as_object_mut() {
                object.insert("gross_up".to_owned(), Value::Bool(true));
                object.insert("allowance".to_owned(), Value::from(allowance));
                object.insert("gross_before_allowance".to_owned(), Value::from(input.gross));
            }
            if input.last {
                outcome.notes.push(Note::GrossUpSettling);
            }
            outcome.allowance = allowance;
            outcome.tax = Some(Tax {
                amount: figured.tax,
                gross: counted.gross,
                pension: input.pension,
                last: input.last,
                working,
                rates: figured.rates,
                art26: false,
                surcharge: 0,
                surcharge_rate: None,
            });
        }
        Err(missing) => outcome.missing.push(missing),
    }

    outcome
}

/// The pay of someone who is not a domestic taxpayer in the month: PPh 26 on what is paid, final.
/// There is no PTKP, monthly table or year-end settlement for it.
fn foreign(rates: &RateSet, worker: &Worker, kept: &Kept, mut outcome: Outcome) -> Outcome {
    outcome.notes.push(Note::ForeignTax);
    if kept.tax_borne && kept.gross_up {
        outcome.gross_up = false;
        outcome.blocked.push(Blocked::GrossUpForeign);
        return outcome;
    }
    if !outcome.missing.is_empty() {
        return outcome;
    }
    let gross = worker.pay + worker.taxable_extra + outcome.thr();
    match art26(rates, gross) {
        Ok((amount, row)) => {
            outcome.tax = Some(Tax {
                amount,
                gross,
                pension: 0,
                last: false,
                working: serde_json::json!({
                    "method": "art26",
                    "gross": gross,
                    "pension": 0,
                    "bps": row.value,
                    "rates": [row.reference()],
                }),
                rates: vec![row.reference()],
                art26: true,
                surcharge: 0,
                surcharge_rate: None,
            });
        }
        Err(missing) => outcome.missing.push(missing),
    }

    outcome
}
