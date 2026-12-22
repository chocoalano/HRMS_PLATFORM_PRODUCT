//! The arithmetic of a period, and the rules that move it on. Tax, BPJS and THR are figured by
//! `statutory`, not here; nothing is paid.

use laravel::time::ToSpan;
use laravel::time::civil::{Date, date};

use super::{Cutoff, PayrollRefusal, Salary, previous_period};
use crate::domains::attendance::DayKind;
use crate::domains::leave::Days;

/// The last day of the month a cut-off may be, so that every month has it.
pub const LATEST_CUTOFF: u8 = 28;

const MONTHS: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// A day as a person says it: `10 Desember 2026`.
pub fn spoken_date(day: Date) -> String {
    let month = usize::try_from(day.month() - 1).ok().and_then(|at| MONTHS.get(at));

    format!("{} {} {}", day.day(), month.copied().unwrap_or("?"), day.year())
}

/// A `YYYY-MM` month as a person says it: `Desember 2026`. Anything else is given back as it came.
pub fn spoken_period(month: &str) -> String {
    let named = month.split_once('-').and_then(|(year, number)| {
        let at = usize::from(number.parse::<u8>().ok()?);
        (year.len() == 4 && number.len() == 2).then_some(())?;

        Some(format!("{} {year}", MONTHS.get(at.checked_sub(1)?)?))
    });

    named.unwrap_or_else(|| month.to_owned())
}

/// The days of the period named by a `YYYY-MM` month.
pub fn period(month: &str, cutoff: Option<u8>) -> Option<(Date, Date)> {
    let (year, number) = month.split_once('-')?;
    if year.len() != 4 || number.len() != 2 {
        return None;
    }
    let first = Date::new(year.parse().ok()?, number.parse().ok()?, 1).ok()?;
    match cutoff {
        None => Some((first, first.last_of_month())),
        Some(day) => {
            let day = i8::try_from(day.clamp(1, LATEST_CUTOFF)).ok()?;
            let before = first.checked_sub(1.month()).ok()?;

            Some((
                date(before.year(), before.month(), day).tomorrow().ok()?,
                date(first.year(), first.month(), day),
            ))
        }
    }
}

/// The days of the period named `month` among those the tenant has: what the setting draws, held
/// to the periods already locked, so that a change of the cut-off day neither counts a day twice
/// nor leaves one out. A period that was locked once keeps its days, also when opened again.
pub fn window(month: &str, cutoff: Option<u8>, kept: &[Cutoff]) -> Option<(Date, Date)> {
    let settled = |one: &&Cutoff| one.state.is_fixed() || one.version > 1;
    if let Some(own) = kept.iter().filter(settled).find(|one| one.period == month) {
        return Some((own.from, own.to));
    }
    let (mut from, mut to) = period(month, cutoff)?;
    let before = previous_period(month)?;
    let earlier = || kept.iter().filter(settled).filter(|one| one.period.as_str() < month);
    if let Some(end) = earlier().map(|one| one.to).max()
        && (end >= from || earlier().any(|one| one.period == before))
    {
        from = end.tomorrow().ok()?;
    }
    let later = || kept.iter().filter(settled).filter(|one| one.period.as_str() > month);
    if let Some(start) = later().map(|one| one.from).min()
        && (start <= to || later().any(|one| previous_period(&one.period).as_deref() == Some(month)))
    {
        to = start.yesterday().ok()?;
    }

    Some((from, to))
}

/// The salary in force on a day; of two from the same day, the one recorded later.
pub fn salary_on(salaries: &[Salary], day: Date) -> Option<&Salary> {
    salaries
        .iter()
        .filter(|one| one.effective_from <= day)
        .max_by_key(|one| (one.effective_from, one.id))
}

/// What overtime is figured on (PP 35/2021 article 32): the basic wage and fixed allowances, or
/// three quarters of the whole where that is more.
pub const fn wage_base(salary: &Salary) -> i64 {
    let fixed = salary.basic + salary.fixed_allowance;
    let floor = salary.monthly() * 3 / 4;
    if salary.variable_allowance > 0 && fixed < floor {
        floor
    } else {
        fixed
    }
}

/// A stretch of approved leave without pay, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unpaid {
    pub from: Date,
    pub to: Date,
    /// Half of its only day.
    pub half: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// Every day of the period, as this person's calendar has it.
    pub days: &'a [(Date, DayKind)],
    pub joined_on: Option<Date>,
    /// The first day no longer employed.
    pub left_on: Option<Date>,
    /// This person's salaries.
    pub salaries: &'a [Salary],
    /// Approved leave without pay.
    pub unpaid: &'a [Unpaid],
    /// Overtime worked, as the day and its minutes times twice their multiplier.
    pub overtime: &'a [(Date, u32)],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pay {
    pub working_days: u32,
    /// Working days employed and with a salary, unpaid leave not yet taken out.
    pub paid_days: u32,
    pub unpaid_days: Days,
    /// Employed working days for which no salary was in force.
    pub days_without_salary: u32,
    pub base_pay: i64,
    pub unpaid_deduction: i64,
    /// Minutes times twice their multiplier, of the overtime that was paid.
    pub weighted_overtime: u32,
    pub overtime_pay: i64,
    pub total: i64,
}

/// Each working day is worth the month's wage in force that day over the period's working days.
pub fn compute(inputs: &Inputs<'_>) -> Pay {
    let mut pay = Pay::default();
    let mut earned: i128 = 0;
    let mut withheld: i128 = 0;
    for &(day, kind) in inputs.days {
        if kind != DayKind::Workday {
            continue;
        }
        pay.working_days += 1;
        let employed =
            inputs.joined_on.is_none_or(|joined| day >= joined) && inputs.left_on.is_none_or(|left| day < left);
        if !employed {
            continue;
        }
        let Some(salary) = salary_on(inputs.salaries, day) else {
            pay.days_without_salary += 1;
            continue;
        };
        pay.paid_days += 1;
        earned += i128::from(salary.monthly());
        // Two halves of one day make it, and nothing takes more than the day.
        let halves: i64 = inputs
            .unpaid
            .iter()
            .filter(|one| day >= one.from && day <= one.to)
            .map(|one| if one.half { 1 } else { 2 })
            .sum::<i64>()
            .min(2);
        pay.unpaid_days += Days::halves(halves);
        withheld += i128::from(salary.monthly()) * i128::from(halves);
    }
    if pay.working_days > 0 {
        pay.base_pay = divided(earned, i128::from(pay.working_days));
        pay.unpaid_deduction = divided(withheld, i128::from(pay.working_days) * 2);
    }
    let mut overtime: i128 = 0;
    let still_here = |day: Date| inputs.left_on.is_none_or(|left| day < left);
    for &(day, weighted) in inputs.overtime.iter().filter(|(day, _)| still_here(*day)) {
        let Some(salary) = salary_on(inputs.salaries, day) else {
            continue;
        };
        pay.weighted_overtime += weighted;
        overtime += i128::from(wage_base(salary)) * i128::from(weighted);
    }
    // An hour's wage is 1/173 of the month's, and 120 weighted units are one hour.
    pay.overtime_pay = divided(overtime, 173 * 120);
    pay.total = pay.base_pay - pay.unpaid_deduction + pay.overtime_pay;

    pay
}

/// To the nearest rupiah, half up.
fn divided(amount: i128, by: i128) -> i64 {
    i64::try_from((amount * 2 + by) / (by * 2)).unwrap_or(i64::MAX)
}

/// Which rules figured a snapshot. Change it when `compute` or what feeds it changes.
pub const RULE_VERSION: &str = "hrms.payroll.rules.v1";

/// Which rules figured a snapshot that holds BPJS, PPh 21 and THR.
pub const RULE_VERSION_STATUTORY: &str = "hrms.payroll.rules.v2";

/// Which rules figured a snapshot that holds a repayment of earned wage as well.
pub const RULE_VERSION_EWA: &str = "hrms.payroll.rules.v3";

/// Which rules figured a snapshot that holds a tax allowance (gross up), the surcharge of someone
/// without NPWP or NIK, PPh 26, or the benefit of a low-interest loan. It is version 3 and these
/// components more.
pub const RULE_VERSION_TAX: &str = "hrms.payroll.rules.v4";

/// The contract finance receives a period in.
pub const EXPORT_CONTRACT: &str = "hrms.payroll.cutoff.v1";

/// The contract of a period that holds BPJS, PPh 21 and THR.
pub const EXPORT_CONTRACT_STATUTORY: &str = "hrms.payroll.cutoff.v2";

/// The contract of a period that also holds a repayment of earned wage (component `ewa`). It is
/// version 2 and one component more, so that a reader of version 2 is never handed one it does not
/// know; periods locked before stay in the contract they were given in.
pub const EXPORT_CONTRACT_EWA: &str = "hrms.payroll.cutoff.v3";

/// The contract of a period that also holds `tax_allowance`, `pph21_surcharge`, `pph26` or
/// `loan_benefit`. It is version 3 and those components more, for the same reason as version 3 was.
pub const EXPORT_CONTRACT_TAX: &str = "hrms.payroll.cutoff.v4";

/// The contract a snapshot is given to finance in: the rules that figured it say which.
pub fn contract_of(rule_version: &str) -> &'static str {
    match rule_version {
        RULE_VERSION_TAX => EXPORT_CONTRACT_TAX,
        RULE_VERSION_EWA => EXPORT_CONTRACT_EWA,
        RULE_VERSION_STATUTORY => EXPORT_CONTRACT_STATUTORY,
        _ => EXPORT_CONTRACT,
    }
}

/// Whether a snapshot carries BPJS, PPh 21 and THR, and so is a payslip and not a breakdown: every
/// rule version after the first does.
pub fn is_statutory(rule_version: &str) -> bool {
    rule_version != RULE_VERSION
}

/// Whether a period may be locked by this person: not by whoever composed the preview, and not
/// while something in the period is unsettled.
pub fn may_lock(prepared_by: &str, locker: &str, blockers: usize) -> Result<(), PayrollRefusal> {
    if prepared_by == locker {
        return Err(PayrollRefusal::SamePerson);
    }
    if blockers > 0 {
        return Err(PayrollRefusal::Blocked);
    }

    Ok(())
}
