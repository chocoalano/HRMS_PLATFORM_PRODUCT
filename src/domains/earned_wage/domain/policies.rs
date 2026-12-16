//! The arithmetic of drawing wages early: what a person may still draw, what it costs, and what a
//! tenant's terms may be. No clock and no database: everything a rule needs is given.

use laravel::time::civil::Date;

use super::{EarnedWageRefusal, FeeBearer, FeeKind, Policy, Standing};

/// The most one withdrawal may be, far from what `i64` cannot add up.
pub const MAX_AMOUNT: i64 = 1_000_000_000_000;
pub const TERMS_MAX: usize = 2000;
/// The highest a percent fee may be: 10% of a withdrawal, in basis points.
pub const FEE_BPS_MAX: i64 = 1000;
pub const FEE_FIXED_MAX: i64 = 1_000_000;

/// What the provider charges for a withdrawal of `amount`.
pub fn fee_for(policy: &Policy, amount: i64) -> i64 {
    match policy.fee_kind {
        FeeKind::None => 0,
        FeeKind::Fixed => policy.fee_value,
        FeeKind::Percent => {
            let scaled = i128::from(amount) * i128::from(policy.fee_value);

            i64::try_from((scaled * 2 + 10_000) / 20_000).unwrap_or(i64::MAX)
        }
    }
}

/// What pay takes back for a withdrawal of `amount`: the sum, and the fee when the employee bears it.
pub fn owed_for(policy: &Policy, amount: i64) -> i64 {
    match policy.fee_bearer {
        FeeBearer::Employee => amount + fee_for(policy, amount),
        FeeBearer::Company => amount,
    }
}

/// How much may still be taken out of pay for a withdrawal, by each of the three rules and by the
/// strictest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    /// Wages earned so far times the cap, less what was drawn and what is certain to be taken.
    pub by_earned: i64,
    /// What the period would pay in all, less the same: the pay may not end below nothing.
    pub by_net: i64,
    /// What installments and withdrawals together may take of the period's pay.
    pub by_cap: i64,
    /// The strictest of the three, and not below nothing.
    pub room: i64,
}

/// What a person may still have taken out of pay for withdrawals, given where their pay stands and
/// what they have drawn in the period already (`taken`: sum owed of withdrawals that hold room).
pub fn limit(policy: &Policy, standing: &Standing, taken: i64) -> Limit {
    let certain = i128::from(taken) + i128::from(standing.installments) + i128::from(standing.statutory);
    let earned = i128::from(standing.earned.max(0)) * i128::from(policy.percent_cap.min(100)) / 100;
    let by_earned = earned - certain;
    let by_net = i128::from(standing.monthly) - certain;
    let pay = i128::from((standing.monthly - standing.statutory).max(0));
    let by_cap = pay * i128::from(standing.deduction_percent.min(100)) / 100
        - i128::from(taken)
        - i128::from(standing.installments);
    let narrow = |amount: i128| i64::try_from(amount).unwrap_or(if amount < 0 { i64::MIN } else { i64::MAX });

    Limit {
        by_earned: narrow(by_earned),
        by_net: narrow(by_net),
        by_cap: narrow(by_cap),
        room: narrow(by_earned.min(by_net).min(by_cap).max(0)),
    }
}

/// The most that may be asked for given `room`, with the fee and the policy's own ceiling counted.
pub fn largest(policy: &Policy, room: i64) -> i64 {
    let ceiling = room.min(policy.max_amount).max(0);
    let mut amount = match (policy.fee_bearer, policy.fee_kind) {
        (FeeBearer::Company, _) | (_, FeeKind::None) => ceiling,
        (FeeBearer::Employee, FeeKind::Fixed) => ceiling - policy.fee_value,
        (FeeBearer::Employee, FeeKind::Percent) => {
            i64::try_from(i128::from(ceiling) * 10_000 / (10_000 + i128::from(policy.fee_value))).unwrap_or(0)
        }
    };
    // Rounding the fee up can leave the sum a rupiah over.
    while amount > 0 && owed_for(policy, amount) > room {
        amount -= 1;
    }

    amount.max(0)
}

/// Whether `amount` may be asked for: within the policy's own bounds, within the number allowed in
/// the period, and within what the person may still have taken out of pay.
pub fn check_amount(
    policy: &Policy,
    limit: &Limit,
    amount: i64,
    made_in_period: usize,
) -> Result<(), EarnedWageRefusal> {
    if !(1..=MAX_AMOUNT).contains(&amount) {
        return Err(EarnedWageRefusal::BadAmount);
    }
    if amount < policy.min_amount {
        return Err(EarnedWageRefusal::BelowMinimum);
    }
    if amount > policy.max_amount {
        return Err(EarnedWageRefusal::AboveMaximum);
    }
    if made_in_period >= usize::from(policy.max_per_period) {
        return Err(EarnedWageRefusal::TooManyInPeriod);
    }
    if owed_for(policy, amount) > limit.room {
        return Err(EarnedWageRefusal::OverLimit);
    }

    Ok(())
}

/// Whether the terms are ones that make sense, so that a typo does not become a loan shark's fee.
pub fn check_policy(policy: &Policy) -> Result<(), EarnedWageRefusal> {
    let fee_sound = match policy.fee_kind {
        FeeKind::None => policy.fee_value == 0,
        FeeKind::Fixed => (0..=FEE_FIXED_MAX).contains(&policy.fee_value),
        FeeKind::Percent => (0..=FEE_BPS_MAX).contains(&policy.fee_value),
    };
    let sound = (1..=100).contains(&policy.percent_cap)
        && policy.min_amount >= 1
        && policy.min_amount <= policy.max_amount
        && policy.max_amount <= MAX_AMOUNT
        && (1..=20).contains(&policy.max_per_period)
        && policy.min_service_months <= 120
        && fee_sound
        && policy.terms_text.chars().count() <= TERMS_MAX;

    if sound {
        Ok(())
    } else {
        Err(EarnedWageRefusal::BadPolicy)
    }
}

/// Whole months from `from` to `to`.
pub fn months_between(from: Date, to: Date) -> i64 {
    let months = i64::from(to.year() - from.year()) * 12 + i64::from(to.month()) - i64::from(from.month());

    if to.day() < from.day() { months - 1 } else { months }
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

/// `Rp 1.250.000`, as an amount is written to a person.
pub fn rupiah(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }

    format!("{}Rp {grouped}", if amount < 0 { "-" } else { "" })
}

/// The fee as the terms say it: `Tanpa biaya.`, `Biaya Rp 5.000, ditanggung karyawan.`, or a percent.
fn fee_line(policy: &Policy) -> String {
    let sum = match policy.fee_kind {
        FeeKind::None => return "Tanpa biaya.".to_owned(),
        _ if policy.fee_value == 0 => return "Tanpa biaya.".to_owned(),
        FeeKind::Fixed => rupiah(policy.fee_value),
        FeeKind::Percent => {
            let (whole, part) = (policy.fee_value / 100, policy.fee_value % 100);
            let percent = match part {
                0 => whole.to_string(),
                part if part % 10 == 0 => format!("{whole},{}", part / 10),
                part => format!("{whole},{part:02}"),
            };

            format!("{percent}% dari jumlah")
        }
    };
    let bearer = match policy.fee_bearer {
        FeeBearer::Employee => "karyawan",
        FeeBearer::Company => "perusahaan",
    };

    format!("Biaya {sum}, ditanggung {bearer}.")
}

/// What an employee agrees to, in the order a person weighs it. The version of the terms goes up
/// whenever one of these lines would read differently (`Policy::changes_terms`).
pub fn terms_lines(policy: &Policy) -> Vec<String> {
    vec![
        format!(
            "Paling banyak {}% dari upah yang sudah Anda hasilkan di periode berjalan, dikurangi penarikan yang belum dipotong, cicilan kasbon, serta perkiraan BPJS dan PPh 21.",
            policy.percent_cap
        ),
        format!(
            "Setiap penarikan antara {} dan {}, paling banyak {} kali per periode.",
            rupiah(policy.min_amount),
            rupiah(policy.max_amount),
            policy.max_per_period
        ),
        if policy.min_service_months > 0 {
            format!("Masa kerja paling sedikit {} bulan.", policy.min_service_months)
        } else {
            "Tanpa syarat masa kerja.".to_owned()
        },
        fee_line(policy),
        "Yang ditarik dipotong dari gaji periode itu lewat payroll. Penarikan tidak menambah penghasilan Anda."
            .to_owned(),
    ]
}
