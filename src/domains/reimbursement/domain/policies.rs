//! What a claim may be, against its category.

use laravel::time::ToSpan;
use laravel::time::civil::Date;

use super::{Category, ReimbursementRefusal};

/// How long after the expense it may still be claimed.
pub const MAX_AGE_DAYS: i64 = 60;
pub const MAX_RECEIPT_BYTES: usize = 5 * 1024 * 1024;
/// Far more than anyone spends for the company, and far enough from `i64::MAX` to add up.
pub const MAX_AMOUNT: i64 = 1_000_000_000_000;

/// How far the total a reader found may be from the amount claimed before an approver is warned, in
/// percent of the amount claimed.
pub const GAP_WARNING_PERCENT: i64 = 1;

/// Whether the total read from a receipt differs from the amount claimed by more than
/// [`GAP_WARNING_PERCENT`]: exactly that much is not a difference, one rupiah more is.
pub fn gap_exceeds(read_total: i64, claimed: i64) -> bool {
    let gap = i128::from(read_total.abs_diff(claimed));

    gap * 100 > i128::from(claimed.max(1)) * i128::from(GAP_WARNING_PERCENT)
}

/// The amount against the category's limits, given what the person already holds in the month and the
/// year of the expense.
pub fn check_limits(
    category: &Category,
    amount: i64,
    held_month: i64,
    held_year: i64,
) -> Result<(), ReimbursementRefusal> {
    if !(1..=MAX_AMOUNT).contains(&amount) {
        return Err(ReimbursementRefusal::BadAmount);
    }
    if category.per_claim.is_some_and(|limit| amount > limit) {
        return Err(ReimbursementRefusal::OverClaimLimit);
    }
    if category.per_month.is_some_and(|limit| held_month + amount > limit) {
        return Err(ReimbursementRefusal::OverMonthLimit);
    }
    if category.per_year.is_some_and(|limit| held_year + amount > limit) {
        return Err(ReimbursementRefusal::OverYearLimit);
    }

    Ok(())
}

/// The amount an approver agrees to, against what was asked: more than nothing and no more than
/// asked, and a reason when it is less.
pub fn check_approved(asked: i64, agreed: i64, reason: Option<&str>) -> Result<(), ReimbursementRefusal> {
    if !(1..=asked).contains(&agreed) {
        return Err(ReimbursementRefusal::BadApprovedAmount);
    }
    if agreed < asked && reason.is_none_or(|reason| reason.trim().is_empty()) {
        return Err(ReimbursementRefusal::NeedsReason);
    }

    Ok(())
}

/// Whether someone who has worked this many months may claim in the category.
pub const fn eligible(months_served: i64, category: &Category) -> bool {
    months_served >= category.min_service_months as i64
}

/// The expense date against today.
pub fn check_date(expense: Date, today: Date) -> laravel::Result<Result<(), ReimbursementRefusal>> {
    if expense > today {
        return Ok(Err(ReimbursementRefusal::FutureDate));
    }
    if expense < today.checked_sub(MAX_AGE_DAYS.days())? {
        return Ok(Err(ReimbursementRefusal::TooOld));
    }

    Ok(Ok(()))
}
