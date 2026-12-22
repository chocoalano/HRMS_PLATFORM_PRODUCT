//! The arithmetic of lending: how much, over how many months, and how much a period can carry.

use laravel::time::civil::Date;

use super::{Advance, AdvanceStatus, Installment, InstallmentStatus, Payoff, Planned, Policy};

/// The largest advance anyone may ask for, far from what `i64` cannot add up.
pub const MAX_PRINCIPAL: i64 = 1_000_000_000_000;

/// The most one may borrow, from the wage of a month.
pub fn ceiling(policy: &Policy, monthly_wage: i64) -> i64 {
    monthly_wage.saturating_mul(i64::from(policy.ceiling_months))
}

/// The principal one person still owes or is about to: all of what waits or was agreed, and what is
/// left to take back of what was paid out. The ceiling holds for all of it together.
pub fn owed_principal(advances: &[Advance], installments: &[Installment]) -> i64 {
    advances
        .iter()
        .map(|advance| match advance.status {
            AdvanceStatus::Pending | AdvanceStatus::Approved => advance.principal,
            AdvanceStatus::Active => installments
                .iter()
                .filter(|one| one.advance_id == advance.id)
                .filter(|one| matches!(one.status, InstallmentStatus::Scheduled | InstallmentStatus::Failed))
                .map(|one| one.principal)
                .sum(),
            AdvanceStatus::Rejected | AdvanceStatus::Cancelled | AdvanceStatus::Settled => 0,
        })
        .fold(0, i64::saturating_add)
}

/// The most of a period's pay that installments may take.
pub fn deduction_cap(period_pay: i64, percent: u8) -> i64 {
    if period_pay <= 0 {
        return 0;
    }

    i64::try_from(i128::from(period_pay) * i128::from(percent.min(100)) / 100).unwrap_or(i64::MAX)
}

/// The payroll month after a day, which is where the first installment falls.
pub fn period_after(day: Date) -> String {
    let (year, month) = if day.month() == 12 {
        (day.year() + 1, 1)
    } else {
        (day.year(), day.month() + 1)
    };

    format!("{year:04}-{month:02}")
}

/// The month after a `YYYY-MM` one.
pub fn following(period: &str) -> Option<String> {
    let (year, month) = period.split_once('-')?;
    let (year, month): (i32, u8) = (year.parse().ok()?, month.parse().ok()?);
    if !(1..=12).contains(&month) {
        return None;
    }

    Some(if month == 12 {
        format!("{:04}-01", year + 1)
    } else {
        format!("{year:04}-{:02}", month + 1)
    })
}

/// Flat interest over the whole tenor: principal x yearly rate x months / 12, to the nearest rupiah
/// (a half rounds up).
pub fn interest_total(principal: i64, bps_per_year: u16, tenor: u8) -> i64 {
    let divisor = i128::from(BPS) * 12;
    let scaled = i128::from(principal) * i128::from(bps_per_year) * i128::from(tenor);

    i64::try_from((scaled * 2 + divisor) / (divisor * 2)).unwrap_or(i64::MAX)
}

/// Basis points in a whole.
const BPS: i64 = 10_000;

/// Installments from `first` on, with the principal and the interest each shared equally. What does
/// not divide goes to the last, so that they always add up to the principal and to the interest.
pub fn schedule(principal: i64, interest: i64, tenor: u8, first: &str) -> Vec<Planned> {
    let tenor = i64::from(tenor.max(1));
    let (each_principal, each_interest) = (principal / tenor, interest / tenor);
    let mut period = first.to_owned();
    let mut installments = Vec::new();
    for number in 1..=tenor {
        let last = number == tenor;
        installments.push(Planned {
            number: u32::try_from(number).unwrap_or(u32::MAX),
            period: period.clone(),
            principal: if last {
                principal - each_principal * (tenor - 1)
            } else {
                each_principal
            },
            interest: if last {
                interest - each_interest * (tenor - 1)
            } else {
                each_interest
            },
        });
        period = following(&period).unwrap_or(period);
    }

    installments
}

/// What paying off the rest of an advance at once takes, in the payroll month `month` (`YYYY-MM`):
/// what is left of the principal, and the interest of the installments that have fallen due by
/// then. The interest of those to come is not asked.
pub fn payoff(installments: &[Installment], month: &str) -> Payoff {
    let mut payoff = Payoff {
        principal: 0,
        interest_due: 0,
        interest_waived: 0,
    };
    for one in installments
        .iter()
        .filter(|one| matches!(one.status, InstallmentStatus::Scheduled | InstallmentStatus::Failed))
    {
        payoff.principal += one.principal;
        if one.period.as_str() <= month {
            payoff.interest_due += one.interest;
        } else {
            payoff.interest_waived += one.interest;
        }
    }

    payoff
}
