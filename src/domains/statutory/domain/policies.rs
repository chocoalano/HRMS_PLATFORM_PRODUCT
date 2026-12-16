//! The arithmetic of BPJS, PPh 21 and THR, from the rates of a day. Nothing here reads or writes
//! anything.
//!
//! Rounding, one rule for each: a contribution and THR are rounded to the nearest rupiah, half up;
//! the tax of a month by the monthly table is rounded down to the rupiah (the regulation names no
//! rounding there, so this is a choice, and the rates page says so); the taxable income of the year
//! is rounded down to the thousand (PMK 168/2023 article 8(4)).

use std::collections::HashSet;

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::rates::{Missing, Rate, RateKind, RateSet};

/// The contributions BPJS collects, which a person may be left out of kind by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ContributionKind {
    Health,
    Jht,
    Jp,
    Jkk,
    Jkm,
}

impl ContributionKind {
    pub const ALL: [Self; 5] = [Self::Health, Self::Jht, Self::Jp, Self::Jkk, Self::Jkm];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::Jht => "jht",
            Self::Jp => "jp",
            Self::Jkk => "jkk",
            Self::Jkm => "jkm",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}

/// What one contribution comes to for one person in one month.
#[derive(Clone, Debug, PartialEq)]
pub struct Contribution {
    pub kind: ContributionKind,
    /// The wage it is figured on, after the cap.
    pub base: i64,
    /// What the employee pays, taken from the pay.
    pub employee: i64,
    /// What the employer pays on top.
    pub employer: i64,
    /// The rows it was figured with.
    pub rates: Vec<Value>,
}

/// `base` times `bps` basis points, to the nearest rupiah, half up.
fn share(base: i64, bps: i64) -> i64 {
    i64::try_from((i128::from(base) * i128::from(bps) + 5_000).div_euclid(10_000)).unwrap_or(i64::MAX)
}

/// The BPJS contributions of a wage, for each kind the person is not left out of. `risk_class` is
/// the employer's JKK class, 1 to 5.
pub fn contributions(
    rates: &RateSet,
    wage: i64,
    risk_class: u8,
    left_out: &HashSet<ContributionKind>,
) -> Result<Vec<Contribution>, Missing> {
    let wage = wage.max(0);
    let mut found = Vec::new();
    for kind in ContributionKind::ALL {
        if left_out.contains(&kind) {
            continue;
        }
        found.push(match kind {
            ContributionKind::Health => both(
                rates,
                kind,
                wage,
                RateKind::HealthEmployee,
                RateKind::HealthEmployer,
                Some(RateKind::HealthCap),
            )?,
            ContributionKind::Jht => both(rates, kind, wage, RateKind::JhtEmployee, RateKind::JhtEmployer, None)?,
            ContributionKind::Jp => both(
                rates,
                kind,
                wage,
                RateKind::JpEmployee,
                RateKind::JpEmployer,
                Some(RateKind::JpCap),
            )?,
            ContributionKind::Jkk => {
                let code = risk_class.to_string();
                let rate = rates.plain(RateKind::Jkk, &code)?;
                Contribution {
                    kind,
                    base: wage,
                    employee: 0,
                    employer: share(wage, rate.value),
                    rates: vec![rate.reference()],
                }
            }
            ContributionKind::Jkm => {
                let rate = rates.plain(RateKind::Jkm, "-")?;
                Contribution {
                    kind,
                    base: wage,
                    employee: 0,
                    employer: share(wage, rate.value),
                    rates: vec![rate.reference()],
                }
            }
        });
    }

    Ok(found)
}

fn both(
    rates: &RateSet,
    kind: ContributionKind,
    wage: i64,
    employee: RateKind,
    employer: RateKind,
    cap: Option<RateKind>,
) -> Result<Contribution, Missing> {
    let employee = rates.plain(employee, "-")?;
    let employer = rates.plain(employer, "-")?;
    let mut references = vec![employee.reference(), employer.reference()];
    let base = match cap {
        Some(cap) => {
            let cap = rates.plain(cap, "-")?;
            references.push(cap.reference());
            wage.min(cap.value)
        }
        None => wage,
    };

    Ok(Contribution {
        kind,
        base,
        employee: share(base, employee.value),
        employer: share(base, employer.value),
        rates: references,
    })
}

/// What was taken for tax and earned so far in the tax year, by the periods before this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ytd {
    pub gross: i64,
    /// What the employee paid to old-age and pension schemes.
    pub pension: i64,
    pub withheld: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Taxable<'a> {
    /// The status at the start of the year, `TK/0` to `K/3`.
    pub status: &'a str,
    /// What the person earned this month, including what the employer pays in BPJS that counts as
    /// income (PMK 168/2023 article 5).
    pub gross: i64,
    /// What the employee pays this month to JHT and JP.
    pub pension: i64,
    /// Months of the year worked, this one included; the position cost allows a month's cap for
    /// each.
    pub months: u32,
    /// The last tax period of the person: December, or the month they stop working.
    pub last: bool,
    pub before: Ytd,
    /// Months of the year the person is a domestic taxpayer: twelve, unless it began after January
    /// or ends before December (PMK 168/2023 appendix I.2.6.c), when the year's net is annualized.
    pub subject_months: u32,
}

/// How the tax of a year is figured in its last period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annual {
    pub gross: i64,
    pub position_cost: i64,
    pub pension: i64,
    pub net: i64,
    pub ptkp: i64,
    /// The taxable income, rounded down to the thousand; of the annualized net when the year is
    /// not a whole one.
    pub taxable: i64,
    /// What the year, or the part of it, owes.
    pub tax: i64,
    pub withheld: i64,
    /// Months the person is a domestic taxpayer in the year.
    pub subject_months: u32,
    /// The net of the year as twelve months of it; the net itself when the year is whole.
    pub annualized_net: i64,
    /// The scale applied to `taxable`, before it is cut to the months: equal to `tax` for a whole year.
    pub full_tax: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Method {
    /// The monthly effective rate of a category.
    Ter { category: &'static str, bps: i64 },
    /// The scale of the law over the year, less what was taken already.
    Annual(Annual),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pph21 {
    /// Taken this month. Negative when the year ends with less tax than was taken.
    pub tax: i64,
    pub method: Method,
    pub rates: Vec<Value>,
}

impl Ytd {
    /// This year so far, with one more month taken in: the tax it took (a refund is negative) and
    /// the figures its line kept.
    pub fn with_month(self, taken: i64, working: &Value) -> Self {
        Self {
            gross: self.gross + working["gross"].as_i64().unwrap_or(0),
            pension: self.pension + working["pension"].as_i64().unwrap_or(0),
            withheld: self.withheld + taken,
        }
    }
}

impl Pph21 {
    /// The figures a line keeps, so that it can be read again without the rates of today.
    pub fn working(&self, input: &Taxable<'_>) -> Value {
        let common = json!({
            "status": input.status,
            "gross": input.gross,
            "pension": input.pension,
            "rates": self.rates,
        });
        let mut working = match &self.method {
            Method::Ter { category, bps } => json!({ "method": "ter", "category": category, "bps": bps }),
            Method::Annual(annual) => json!({
                "method": "annual",
                "year_gross": annual.gross,
                "position_cost": annual.position_cost,
                "year_pension": annual.pension,
                "net": annual.net,
                "ptkp": annual.ptkp,
                "taxable": annual.taxable,
                "annual_tax": annual.tax,
                "withheld_before": annual.withheld,
                "months": input.months,
                "subject_months": annual.subject_months,
                "annualized_net": annual.annualized_net,
                "full_tax": annual.full_tax,
            }),
        };
        if let (Some(target), Some(source)) = (working.as_object_mut(), common.as_object()) {
            target.extend(source.clone());
        }

        working
    }
}

/// The monthly table a status is looked up in (PP 58/2023 article 2(4)), by the status at the
/// start of the tax year.
pub fn category(status: &str) -> Option<&'static str> {
    match status {
        "TK/0" | "TK/1" | "K/0" => Some("A"),
        "TK/2" | "TK/3" | "K/1" | "K/2" => Some("B"),
        "K/3" => Some("C"),
        _ => None,
    }
}

/// The tax of the year on a taxable income, by the layers of the law.
pub fn tax_on(taxable: i64, layers: &[Rate]) -> i64 {
    let total: i128 = layers
        .iter()
        .map(|layer| {
            let top = layer.upper.map_or(taxable, |upper| upper.min(taxable));
            i128::from((top - layer.lower).max(0)) * i128::from(layer.value)
        })
        .sum();

    i64::try_from(total.div_euclid(10_000)).unwrap_or(i64::MAX)
}

/// The PPh 21 of a month: by the monthly rate table, or, in the last period of the year, by the
/// scale of the law over the whole year less what has been taken.
pub fn pph21(rates: &RateSet, input: &Taxable<'_>) -> Result<Pph21, Missing> {
    let Some(category) = category(input.status) else {
        return Err(Missing {
            kind: RateKind::Ptkp,
            code: input.status.to_owned(),
        });
    };
    if !input.last {
        let table = rates.table(RateKind::Ter, category)?;
        let gross = input.gross.max(0);
        let row = table
            .iter()
            .find(|row| gross >= row.lower && row.upper.is_none_or(|upper| gross <= upper))
            .ok_or_else(|| Missing {
                kind: RateKind::Ter,
                code: category.to_owned(),
            })?;
        let tax = i64::try_from((i128::from(gross) * i128::from(row.value)).div_euclid(10_000)).unwrap_or(i64::MAX);

        return Ok(Pph21 {
            tax,
            method: Method::Ter {
                category,
                bps: row.value,
            },
            rates: vec![row.reference()],
        });
    }

    let ptkp = rates.plain(RateKind::Ptkp, input.status)?;
    let cost_share = rates.plain(RateKind::PositionCost, "-")?;
    let cost_cap = rates.plain(RateKind::PositionCostCap, "-")?;
    let layers = rates.table(RateKind::TaxLayer, "-")?;
    let gross = input.before.gross + input.gross;
    let pension = input.before.pension + input.pension;
    let position_cost = share(gross.max(0), cost_share.value).min(cost_cap.value * i64::from(input.months.max(1)));
    let net = gross - position_cost - pension;
    // A person who is a domestic taxpayer for part of the year has the net of that part made a
    // year's, and the tax on it cut back to the months (PMK 168/2023 appendix I.2.6.c). The
    // regulation names no rounding for either step, so each is rounded down.
    let subject_months = input.subject_months.clamp(1, 12);
    let annualized_net = if subject_months < 12 {
        i64::try_from(i128::from(net) * 12 / i128::from(subject_months)).unwrap_or(i64::MAX)
    } else {
        net
    };
    let taxable = (annualized_net - ptkp.value).max(0) / 1_000 * 1_000;
    let full_tax = tax_on(taxable, layers);
    let annual_tax = if subject_months < 12 {
        i64::try_from(i128::from(full_tax) * i128::from(subject_months) / 12).unwrap_or(i64::MAX)
    } else {
        full_tax
    };
    let mut references = vec![ptkp.reference(), cost_share.reference(), cost_cap.reference()];
    references.extend(layers.iter().filter(|layer| taxable > layer.lower).map(Rate::reference));

    Ok(Pph21 {
        tax: annual_tax - input.before.withheld,
        method: Method::Annual(Annual {
            gross,
            position_cost,
            pension,
            net,
            ptkp: ptkp.value,
            taxable,
            tax: annual_tax,
            withheld: input.before.withheld,
            subject_months,
            annualized_net,
            full_tax,
        }),
        rates: references,
    })
}

/// Whole months from one day to another, by the calendar. A month ending on the last day of the
/// month counts whole.
pub fn completed_months(from: Date, to: Date) -> u32 {
    if to < from {
        return 0;
    }
    let months = (i32::from(to.year()) - i32::from(from.year())) * 12 + i32::from(to.month()) - i32::from(from.month());
    let whole = to.day() >= from.day() || to == to.last_of_month();

    u32::try_from(if whole { months } else { months - 1 }).unwrap_or(0)
}

/// What the holiday allowance is: a month's wage after twelve months of work; with less, as many
/// twelfths as there are whole months; nothing before a month (Permenaker 6/2016 articles 2 and 3).
pub fn thr(wage: i64, joined_on: Date, holiday: Date) -> i64 {
    match completed_months(joined_on, holiday) {
        0 => 0,
        months if months >= 12 => wage.max(0),
        months => i64::try_from((i128::from(wage.max(0)) * i128::from(months) * 2 + 12).div_euclid(24)).unwrap_or(0),
    }
}

/// The tax the company pays on someone's pay when that tax is pay as well, so that what they take
/// home is `base` (PMK 168/2023 appendix I.4, Tuan G: a full gross up). The allowance `a` is the
/// tax on `base + a`. It is found from `a = 0` by taking the tax of what is found, and stops when
/// the tax is the allowance. The tax grows slower than the pay, so this settles; it is
/// deterministic, and whole rupiah all along. In the month that settles the year the tax can be
/// negative (more was taken than the year owes), and so can the allowance then.
///
/// `Ok(None)` when it has not settled after [`GROSS_UP_STEPS`] steps, as when a step of the monthly
/// table makes the tax jump over the allowance so that none fits exactly: the caller does not guess.
pub fn gross_up(base: i64, mut tax_on: impl FnMut(i64) -> Result<i64, Missing>) -> Result<Option<i64>, Missing> {
    let mut allowance = 0;
    for _ in 0..GROSS_UP_STEPS {
        let tax = tax_on(base.saturating_add(allowance))?;
        if tax == allowance {
            return Ok(Some(allowance));
        }
        allowance = tax;
    }

    Ok(None)
}

/// Steps [`gross_up`] takes before giving up. The tax is at most 35% of what it is taken on, so a
/// few dozen are far more than any pay needs.
pub const GROSS_UP_STEPS: usize = 60;

/// What 20% higher is, of a tax that is `tax` for someone with an NPWP: `bps` basis points of it,
/// rounded down, on the side of the tax (a refund is cut the same way). UU PPh article 21(5a).
pub fn surcharge(tax: i64, bps: i64) -> i64 {
    let part = i64::try_from(i128::from(tax.unsigned_abs()) * i128::from(bps) / 10_000).unwrap_or(i64::MAX);

    if tax < 0 { -part } else { part }
}

/// PPh 26 of a month on pay to a non-resident individual: the rate of the day times the whole gross,
/// rounded down, with nothing taken off (PMK 168/2023 articles 12(9) and 14(1)).
pub fn art26(rates: &RateSet, gross: i64) -> Result<(i64, Rate), Missing> {
    let rate = rates.plain(RateKind::Art26, "-")?;
    let tax = i64::try_from(i128::from(gross.max(0)) * i128::from(rate.value) / 10_000).unwrap_or(i64::MAX);

    Ok((tax, rate.clone()))
}

/// A benefit in kind that a loan is, and how it was figured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoanBenefit {
    /// What the employer's money costs it for the month.
    pub cost: i64,
    /// What the employee paid in interest for it.
    pub paid: i64,
    pub benefit: i64,
    pub rate: Value,
}

/// The benefit of a loan to an employee for one month, as the DJP memo ND-14/PJ/PJ.02/2024 (8 Jul
/// 2024, point 2.e) has it: what the employer pays for the money lent, less what the employee pays
/// of interest, when that is more than nothing. The employer's cost of fund is a rate it states
/// (`loan_cost_of_fund`); without it a loan is not valued, since the memo's measure is the
/// employer's own cost, which this module cannot know.
pub fn loan_benefit(rates: &RateSet, opening: i64, interest_paid: i64) -> Option<LoanBenefit> {
    let rate = rates.plain(RateKind::LoanCostOfFund, "-").ok()?;
    let cost = i64::try_from((i128::from(opening.max(0)) * i128::from(rate.value) * 2 + 120_000) / 240_000)
        .unwrap_or(i64::MAX);
    let benefit = cost - interest_paid.max(0);
    (benefit > 0).then(|| LoanBenefit {
        cost,
        paid: interest_paid.max(0),
        benefit,
        rate: rate.reference(),
    })
}
