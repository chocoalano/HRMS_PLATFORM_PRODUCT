//! What may be lent and how it is taken back. No database: these are rules.

use crate::domains::cash_advance::{
    AdvanceStatus, Installment, InstallmentStatus, Planned, Policy, ceiling, deduction_cap, following, interest_total,
    payoff, period_after, schedule,
};

#[test]
fn the_terms_without_a_saved_row_are_three_wages_over_a_year_with_half_of_the_pay_at_most() {
    let policy = Policy::default();

    assert_eq!(
        (
            policy.ceiling_months,
            policy.max_tenor,
            policy.max_open,
            policy.min_service_months,
            policy.deduction_percent
        ),
        (3, 12, 1, 3, 50)
    );
    assert_eq!((policy.interest_bps_per_year, policy.max_interest_bps), (0, 2400));
    assert_eq!(ceiling(&policy, 10_000_000), 30_000_000);
}

#[test]
fn the_ceiling_does_not_overflow_for_an_absurd_wage() {
    assert_eq!(ceiling(&Policy::default(), i64::MAX), i64::MAX);
}

fn planned(number: u32, period: &str, principal: i64, interest: i64) -> Planned {
    Planned {
        number,
        period: period.to_owned(),
        principal,
        interest,
    }
}

#[test]
fn installments_add_up_to_the_principal_with_the_remainder_in_the_last() {
    let rows = schedule(1_000_000, 0, 3, "2027-01");

    assert_eq!(
        rows,
        vec![
            planned(1, "2027-01", 333_333, 0),
            planned(2, "2027-02", 333_333, 0),
            planned(3, "2027-03", 333_334, 0),
        ]
    );
    assert_eq!(rows.iter().map(Planned::amount).sum::<i64>(), 1_000_000);
}

#[test]
fn interest_is_flat_over_the_tenor_and_rounded_to_the_rupiah() {
    // principal, yearly rate in basis points, months, interest in all
    let table: [(i64, u16, u8, i64); 11] = [
        (1_000_000, 1200, 3, 30_000),
        (1_000_000, 1200, 12, 120_000),
        (1_000_000, 0, 12, 0),
        (5_000_000, 600, 6, 150_000),
        (2_500_000, 2400, 24, 1_200_000),
        // 41,666.708 rounds up, 33,333.33 rounds down, 24,999.975 rounds up
        (1_000_001, 1000, 5, 41_667),
        (1_000_000, 1000, 4, 33_333),
        (999_999, 1000, 3, 25_000),
        // exactly half a rupiah rounds up
        (10_000, 6, 1, 1),
        (30_000, 6, 1, 2),
        // far beyond what one can borrow still adds up
        (1_000_000_000_000, 10_000, 60, 5_000_000_000_000),
    ];

    for (principal, bps, tenor, expected) in table {
        assert_eq!(
            interest_total(principal, bps, tenor),
            expected,
            "{principal} at {bps} for {tenor}"
        );
    }
}

#[test]
fn the_example_of_a_million_over_three_months_at_twelve_percent_is_worked_out_by_the_month() {
    let interest = interest_total(1_000_000, 1200, 3);
    let rows = schedule(1_000_000, interest, 3, "2027-01");

    assert_eq!(interest, 30_000);
    assert_eq!(
        rows,
        vec![
            planned(1, "2027-01", 333_333, 10_000),
            planned(2, "2027-02", 333_333, 10_000),
            planned(3, "2027-03", 333_334, 10_000),
        ]
    );
    assert_eq!(
        rows.iter().map(Planned::amount).collect::<Vec<_>>(),
        [343_333, 343_333, 343_334]
    );
    assert_eq!(rows.iter().map(Planned::amount).sum::<i64>(), 1_030_000);
}

#[test]
fn what_does_not_divide_in_the_interest_goes_to_the_last_installment_too() {
    // 100 over 3 months: 33, 33, 34
    let rows = schedule(300_000, 100, 3, "2027-01");

    assert_eq!(rows.iter().map(|one| one.interest).collect::<Vec<_>>(), [33, 33, 34]);
    assert_eq!(rows.iter().map(|one| one.interest).sum::<i64>(), 100);
    assert_eq!(rows.iter().map(|one| one.principal).sum::<i64>(), 300_000);
}

#[test]
fn a_schedule_runs_over_the_new_year() {
    let periods: Vec<String> = schedule(600_000, 0, 3, "2026-11")
        .into_iter()
        .map(|one| one.period)
        .collect();

    assert_eq!(periods, ["2026-11", "2026-12", "2027-01"]);
}

#[test]
fn one_installment_takes_it_all() {
    assert_eq!(
        schedule(750_000, 9_000, 1, "2027-01"),
        vec![planned(1, "2027-01", 750_000, 9_000)]
    );
}

fn installment(number: u32, period: &str, status: InstallmentStatus) -> Installment {
    Installment {
        id: u64::from(number),
        advance_id: 1,
        number,
        period: period.to_owned(),
        amount: 343_333,
        principal: 333_333,
        interest: 10_000,
        status,
        cutoff_id: None,
        note: None,
    }
}

#[test]
fn paying_off_early_asks_the_principal_and_the_interest_that_has_fallen_due_only() {
    let rows = [
        installment(1, "2027-01", InstallmentStatus::Deducted),
        installment(2, "2027-02", InstallmentStatus::Scheduled),
        installment(3, "2027-03", InstallmentStatus::Scheduled),
        installment(4, "2027-04", InstallmentStatus::Scheduled),
    ];

    let in_february = payoff(&rows, "2027-02");
    assert_eq!(
        (
            in_february.principal,
            in_february.interest_due,
            in_february.interest_waived
        ),
        (999_999, 10_000, 20_000)
    );
    assert_eq!(in_february.to_pay(), 1_009_999);

    let before_the_first = payoff(&rows, "2026-12");
    assert_eq!(
        (
            before_the_first.principal,
            before_the_first.interest_due,
            before_the_first.interest_waived
        ),
        (999_999, 0, 30_000)
    );
    // a failed installment is owed with its interest, and what was taken or waived is not asked again
    let rows = [
        installment(1, "2027-01", InstallmentStatus::Failed),
        installment(2, "2027-02", InstallmentStatus::Waived),
        installment(3, "2027-03", InstallmentStatus::Deducted),
    ];
    assert_eq!(payoff(&rows, "2027-06").to_pay(), 343_333);
}

#[test]
fn a_rate_reads_as_a_person_would_say_it() {
    use crate::domains::cash_advance::request_cash_advance::percent;

    assert_eq!(percent(1200), "12%");
    assert_eq!(percent(1250), "12,5%");
    assert_eq!(percent(1205), "12,05%");
    assert_eq!(percent(0), "0%");
}

#[test]
fn the_first_installment_falls_in_the_month_after_the_money_is_paid_out() {
    assert_eq!(period_after("2026-12-15".parse().unwrap()), "2027-01");
    assert_eq!(period_after("2026-01-31".parse().unwrap()), "2026-02");
}

#[test]
fn the_month_after_one_that_is_not_a_month_is_nothing() {
    assert_eq!(following("2026-12").as_deref(), Some("2027-01"));
    assert_eq!(following("2026-13"), None);
    assert_eq!(following("soon"), None);
}

#[test]
fn installments_may_take_only_a_share_of_the_pay() {
    assert_eq!(deduction_cap(10_000_000, 50), 5_000_000);
    assert_eq!(deduction_cap(10_000_001, 50), 5_000_000);
    assert_eq!(deduction_cap(0, 50), 0);
    assert_eq!(deduction_cap(-1, 50), 0);
    assert_eq!(deduction_cap(10_000_000, 100), 10_000_000);
}

#[test]
fn only_what_is_asked_agreed_or_being_paid_back_counts_as_open() {
    assert!(AdvanceStatus::Pending.is_open());
    assert!(AdvanceStatus::Approved.is_open());
    assert!(AdvanceStatus::Active.is_open());
    assert!(!AdvanceStatus::Rejected.is_open());
    assert!(!AdvanceStatus::Cancelled.is_open());
    assert!(!AdvanceStatus::Settled.is_open());
}

mod lent_in_a_month {
    use std::collections::HashMap;

    use laravel::time::Timestamp;

    use crate::domains::cash_advance::request_cash_advance::lending;
    use crate::domains::cash_advance::{Advance, AdvanceStatus, Installment, InstallmentStatus};

    fn advance(id: u64, employee_id: u64, disbursed_on: Option<&str>) -> Advance {
        Advance {
            id,
            employee_id,
            principal: 3_000_000,
            tenor: 3,
            interest_bps: 600,
            interest_total: 30_000,
            reason: "Biaya sekolah".to_owned(),
            status: AdvanceStatus::Active,
            requested_by_sub: "sub-budi".to_owned(),
            disbursed_on: disbursed_on.map(|day| day.parse().unwrap()),
            disbursed_ref: None,
            settled_on: None,
            created_at: "2026-10-01T02:00:00Z".parse::<Timestamp>().unwrap(),
        }
    }

    fn installment(advance_id: u64, number: u32, period: &str, status: InstallmentStatus) -> Installment {
        Installment {
            id: advance_id * 10 + u64::from(number),
            advance_id,
            number,
            period: period.to_owned(),
            amount: 1_010_000,
            principal: 1_000_000,
            interest: 10_000,
            status,
            cutoff_id: None,
            note: None,
        }
    }

    #[test]
    fn the_principal_at_the_start_of_a_month_is_what_is_still_to_be_taken_and_the_interest_is_that_months() {
        let advances = [advance(1, 7, Some("2026-10-05"))];
        let installments = [
            installment(1, 1, "2026-10", InstallmentStatus::Deducted),
            installment(1, 2, "2026-11", InstallmentStatus::Scheduled),
            installment(1, 3, "2026-12", InstallmentStatus::Scheduled),
        ];

        // November: the second and the third are still to come.
        assert_eq!(
            lending(&advances, &installments, "2026-11"),
            HashMap::from([(7, (2_000_000, 10_000))])
        );
        // December: only the last.
        assert_eq!(
            lending(&advances, &installments, "2026-12"),
            HashMap::from([(7, (1_000_000, 10_000))])
        );
        // January: nothing is left, so the employee is not listed.
        assert!(lending(&advances, &installments, "2027-01").is_empty());
    }

    #[test]
    fn a_waived_or_settled_installment_and_an_advance_not_yet_paid_out_do_not_count() {
        let advances = [advance(1, 7, Some("2026-12-01")), advance(2, 8, None)];
        let installments = [
            installment(1, 1, "2026-12", InstallmentStatus::Waived),
            installment(1, 2, "2027-01", InstallmentStatus::Scheduled),
            installment(2, 1, "2026-12", InstallmentStatus::Scheduled),
        ];

        // The waived one is not owed: only January's principal stands, and December has no interest.
        assert_eq!(
            lending(&advances, &installments, "2026-12"),
            HashMap::from([(7, (1_000_000, 0))])
        );
        // Paid out in December: November is before it.
        assert!(lending(&advances, &installments, "2026-11").is_empty());
    }
}
