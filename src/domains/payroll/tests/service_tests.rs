//! The arithmetic of the payroll simulation.

use laravel::time::ToSpan;
use laravel::time::civil::{Date, date};

use crate::domains::attendance::DayKind;
use crate::domains::leave::Days;
use crate::domains::payroll::{Inputs, Salary, Unpaid, compute, period, wage_base};

fn salary(effective_from: Date, basic: i64, fixed: i64, variable: i64) -> Salary {
    Salary {
        id: 1,
        employee_id: 1,
        effective_from,
        basic,
        fixed_allowance: fixed,
        variable_allowance: variable,
        grade: None,
    }
}

/// Twenty working days, with a weekend and a holiday that count for nothing.
fn days() -> Vec<(Date, DayKind)> {
    let first = date(2027, 3, 1);
    let mut days: Vec<(Date, DayKind)> = (0..20)
        .map(|offset| (first.checked_add(offset.days()).unwrap(), DayKind::Workday))
        .collect();
    days.push((date(2027, 3, 21), DayKind::RestDay));
    days.push((date(2027, 3, 22), DayKind::Holiday));

    days
}

#[test]
fn a_period_is_a_month_or_runs_from_the_day_after_the_cut_off() {
    assert_eq!(period("2026-12", None), Some((date(2026, 12, 1), date(2026, 12, 31))));
    assert_eq!(
        period("2026-12", Some(25)),
        Some((date(2026, 11, 26), date(2026, 12, 25)))
    );
    assert_eq!(
        period("2027-01", Some(25)),
        Some((date(2026, 12, 26), date(2027, 1, 25)))
    );
    assert_eq!(period("2026-13", None), None);
    assert_eq!(period("12-2026", None), None);
}

#[test]
fn overtime_is_figured_on_at_least_three_quarters_of_the_whole_wage() {
    let day = date(2027, 1, 1);

    assert_eq!(wage_base(&salary(day, 4_000_000, 1_000_000, 0)), 5_000_000);
    assert_eq!(wage_base(&salary(day, 3_000_000, 0, 2_000_000)), 3_750_000);
    assert_eq!(wage_base(&salary(day, 8_000_000, 0, 2_000_000)), 8_000_000);
}

#[test]
fn pays_each_working_day_at_the_salary_in_force() {
    let days = days();
    let ten = salary(date(2026, 1, 1), 10_000_000, 0, 0);
    let twelve = Salary {
        id: 2,
        ..salary(date(2027, 3, 11), 12_000_000, 0, 0)
    };
    let salaries = [ten.clone(), twelve];
    let base = Inputs {
        days: &days,
        joined_on: None,
        left_on: None,
        salaries: std::slice::from_ref(&ten),
        unpaid: &[],
        overtime: &[],
    };

    let full = compute(&base);
    assert_eq!(
        (full.working_days, full.paid_days, full.base_pay, full.total),
        (20, 20, 10_000_000, 10_000_000)
    );

    let joined = compute(&Inputs {
        joined_on: Some(date(2027, 3, 11)),
        ..base
    });
    assert_eq!((joined.paid_days, joined.base_pay), (10, 5_000_000));

    let left = compute(&Inputs {
        left_on: Some(date(2027, 3, 6)),
        ..base
    });
    assert_eq!((left.paid_days, left.base_pay), (5, 2_500_000));

    let raised = compute(&Inputs {
        salaries: &salaries,
        ..base
    });
    assert_eq!(raised.base_pay, 11_000_000);
}

#[test]
fn takes_out_unpaid_leave_and_adds_overtime() {
    let days = days();
    let salaries = [salary(date(2026, 1, 1), 10_000_000, 0, 0)];

    let pay = compute(&Inputs {
        days: &days,
        joined_on: None,
        left_on: None,
        salaries: &salaries,
        unpaid: &[Unpaid {
            from: date(2027, 3, 2),
            to: date(2027, 3, 3),
            half: false,
        }],
        // Five and a half multiplied hours.
        overtime: &[(date(2027, 3, 4), 660)],
    });

    assert_eq!((pay.unpaid_days, pay.unpaid_deduction), (Days::whole(2), 1_000_000));
    assert_eq!(pay.overtime_pay, 317_919);
    assert_eq!(pay.total, 10_000_000 - 1_000_000 + 317_919);
}

#[test]
fn days_before_any_salary_are_counted_as_missing() {
    let days = days();
    let salaries = [salary(date(2027, 3, 11), 10_000_000, 0, 0)];

    let pay = compute(&Inputs {
        days: &days,
        joined_on: None,
        left_on: None,
        salaries: &salaries,
        unpaid: &[],
        overtime: &[],
    });

    assert_eq!((pay.days_without_salary, pay.base_pay), (10, 5_000_000));
}

#[test]
fn overtime_after_the_employment_ended_is_not_added() {
    let days = days();
    let salaries = [salary(date(2026, 1, 1), 10_000_000, 0, 0)];

    let pay = compute(&Inputs {
        days: &days,
        joined_on: None,
        left_on: Some(date(2027, 3, 6)),
        salaries: &salaries,
        unpaid: &[],
        overtime: &[(date(2027, 3, 8), 660)],
    });

    assert_eq!(pay.overtime_pay, 0);
}

#[test]
fn half_a_day_without_pay_takes_out_half_a_day() {
    let days = days();
    let salaries = [salary(date(2026, 1, 1), 10_000_000, 0, 0)];
    let half = |day| Unpaid {
        from: day,
        to: day,
        half: true,
    };
    // Both halves of the third, and one of the second.
    let unpaid = [half(date(2027, 3, 2)), half(date(2027, 3, 3)), half(date(2027, 3, 3))];

    let pay = compute(&Inputs {
        days: &days,
        joined_on: None,
        left_on: None,
        salaries: &salaries,
        unpaid: &unpaid,
        overtime: &[],
    });

    assert_eq!((pay.unpaid_days, pay.unpaid_deduction), (Days::halves(3), 750_000));
    assert_eq!(pay.unpaid_days.to_string(), "1,5");
}
