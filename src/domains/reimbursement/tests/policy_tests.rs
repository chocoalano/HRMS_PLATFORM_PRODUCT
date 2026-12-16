//! What a claim may be against its category. No database: these are rules.

use laravel::time::civil::Date;

use crate::domains::reimbursement::{
    Category, MAX_AMOUNT, ReimbursementRefusal, check_approved, check_date, check_limits, eligible,
};

fn category() -> Category {
    Category {
        id: 1,
        name: "Transport".to_owned(),
        per_claim: Some(500_000),
        per_month: Some(1_000_000),
        per_year: Some(6_000_000),
        needs_receipt: false,
        taxable: false,
        min_service_months: 3,
        archived: false,
    }
}

#[test]
fn a_claim_over_the_limit_per_claim_is_refused_by_one_rupiah() {
    assert_eq!(check_limits(&category(), 500_000, 0, 0), Ok(()));
    assert_eq!(
        check_limits(&category(), 500_001, 0, 0),
        Err(ReimbursementRefusal::OverClaimLimit)
    );
}

#[test]
fn what_is_held_counts_against_the_month_and_the_year() {
    let kind = category();
    assert_eq!(check_limits(&kind, 100_000, 900_000, 900_000), Ok(()));
    assert_eq!(
        check_limits(&kind, 100_001, 900_000, 900_000),
        Err(ReimbursementRefusal::OverMonthLimit)
    );
    assert_eq!(
        check_limits(&kind, 100_000, 0, 5_900_001),
        Err(ReimbursementRefusal::OverYearLimit)
    );
}

#[test]
fn nothing_negative_or_beyond_counting_is_an_amount() {
    for amount in [0, -1, i64::MIN, MAX_AMOUNT + 1, i64::MAX] {
        assert_eq!(
            check_limits(&category(), amount, 0, 0),
            Err(ReimbursementRefusal::BadAmount),
            "{amount}"
        );
    }
}

#[test]
fn a_category_without_limits_takes_any_amount_that_can_be_added_up() {
    let open = Category {
        per_claim: None,
        per_month: None,
        per_year: None,
        ..category()
    };

    assert_eq!(check_limits(&open, MAX_AMOUNT, MAX_AMOUNT, MAX_AMOUNT), Ok(()));
}

#[test]
fn service_is_counted_in_whole_months() {
    let kind = category();

    assert!(!eligible(2, &kind));
    assert!(eligible(3, &kind));
    assert!(eligible(
        0,
        &Category {
            min_service_months: 0,
            ..kind
        }
    ));
}

#[test]
fn an_expense_may_not_be_dated_ahead_or_older_than_sixty_days() -> laravel::Result<()> {
    let today: Date = "2026-12-14".parse()?;

    assert_eq!(check_date(today, today)?, Ok(()));
    assert_eq!(check_date("2026-10-15".parse()?, today)?, Ok(()));
    assert_eq!(
        check_date("2026-10-14".parse()?, today)?,
        Err(ReimbursementRefusal::TooOld)
    );
    assert_eq!(
        check_date("2026-12-15".parse()?, today)?,
        Err(ReimbursementRefusal::FutureDate)
    );

    Ok(())
}

#[test]
fn an_approver_agrees_to_something_up_to_what_was_asked_and_says_why_when_it_is_less() {
    assert_eq!(check_approved(400_000, 400_000, None), Ok(()));
    assert_eq!(check_approved(400_000, 1, Some("Hanya sebagian")), Ok(()));
    assert_eq!(check_approved(400_000, 399_999, Some(" Hanya sebagian ")), Ok(()));
    assert_eq!(
        check_approved(400_000, 399_999, None),
        Err(ReimbursementRefusal::NeedsReason)
    );
    assert_eq!(
        check_approved(400_000, 399_999, Some("   ")),
        Err(ReimbursementRefusal::NeedsReason)
    );
    assert_eq!(
        check_approved(400_000, 0, Some("Tidak jadi")),
        Err(ReimbursementRefusal::BadApprovedAmount)
    );
    assert_eq!(
        check_approved(400_000, -5, Some("Tidak jadi")),
        Err(ReimbursementRefusal::BadApprovedAmount)
    );
    assert_eq!(
        check_approved(400_000, 400_001, Some("Lebih")),
        Err(ReimbursementRefusal::BadApprovedAmount)
    );
}
