//! What may be drawn, as arithmetic: no clock and no database, so each rule is a table.

use crate::domains::earned_wage::domain::provider::{ERROR_REFUSED, ERROR_UNREADABLE};
use crate::domains::earned_wage::{
    Checked, Disbursed, EarnedWageRefusal, FeeBearer, FeeKind, Policy, ProviderKind, Sandbox, Standing, check_amount,
    check_policy, fee_for, following, largest, limit, months_between, owed_for, parse_checked, parse_disbursed,
};

fn policy() -> Policy {
    Policy {
        enabled: true,
        percent_cap: 50,
        min_amount: 100_000,
        max_amount: 5_000_000,
        max_per_period: 3,
        ..Policy::default()
    }
}

/// 10 million a month, 4 million earned so far, nothing else certain.
fn standing() -> Standing {
    Standing {
        period: "2026-12".to_owned(),
        from: "2026-12-01".parse().unwrap(),
        to: "2026-12-31".parse().unwrap(),
        earned: 4_000_000,
        monthly: 10_000_000,
        installments: 0,
        statutory: 0,
        deduction_percent: 50,
    }
}

#[test]
fn the_limit_is_the_strictest_of_the_cap_on_earned_wage_the_net_and_the_deduction_cap() {
    let table = [
        // earned, monthly, installments, statutory, taken, percent, room
        ("cap on earned", 4_000_000, 10_000_000, 0, 0, 0, 50, 2_000_000),
        ("drawn already", 4_000_000, 10_000_000, 0, 0, 500_000, 50, 1_500_000),
        (
            "kasbon and tax first",
            4_000_000,
            10_000_000,
            1_000_000,
            500_000,
            0,
            50,
            500_000,
        ),
        (
            "pay may not end below nothing",
            8_000_000,
            1_000_000,
            900_000,
            0,
            0,
            100,
            100_000,
        ),
        (
            "the deduction cap",
            20_000_000,
            10_000_000,
            2_000_000,
            0,
            1_000_000,
            50,
            2_000_000,
        ),
        ("nothing earned yet", 0, 10_000_000, 0, 0, 0, 50, 0),
        ("no wage at all", 0, 0, 0, 0, 0, 50, 0),
        (
            "deductions already past it",
            4_000_000,
            10_000_000,
            2_500_000,
            0,
            0,
            50,
            0,
        ),
        (
            "no cap allowed to installments and draws",
            4_000_000,
            10_000_000,
            0,
            0,
            0,
            0,
            0,
        ),
    ];
    for (name, earned, monthly, installments, statutory, taken, percent, room) in table {
        let standing = Standing {
            earned,
            monthly,
            installments,
            statutory,
            deduction_percent: percent,
            ..standing()
        };

        assert_eq!(limit(&policy(), &standing, taken).room, room, "{name}");
    }
}

#[test]
fn a_new_period_starts_with_nothing_earned_and_nothing_drawn() {
    let first_day = Standing {
        earned: 0,
        ..standing()
    };

    assert_eq!(limit(&policy(), &first_day, 0).room, 0);
    // What was drawn in the earlier period is not counted in this one: `taken` is of the period.
    assert_eq!(limit(&policy(), &standing(), 0).room, 2_000_000);
}

#[test]
fn someone_who_joins_mid_period_may_draw_only_half_of_what_they_have_earned() {
    let joined = Standing {
        earned: 600_000,
        monthly: 3_000_000,
        ..standing()
    };

    assert_eq!(limit(&policy(), &joined, 0).room, 300_000);
    assert_eq!(
        check_amount(&policy(), &limit(&policy(), &joined, 0), 300_000, 0),
        Ok(())
    );
    assert_eq!(
        check_amount(&policy(), &limit(&policy(), &joined, 0), 300_001, 0),
        Err(EarnedWageRefusal::OverLimit)
    );
}

#[test]
fn an_amount_is_accepted_at_the_limit_and_refused_a_rupiah_over() {
    let figured = limit(&policy(), &standing(), 0);
    assert_eq!(figured.room, 2_000_000);

    assert_eq!(check_amount(&policy(), &figured, 2_000_000, 0), Ok(()));
    assert_eq!(
        check_amount(&policy(), &figured, 2_000_001, 0),
        Err(EarnedWageRefusal::OverLimit)
    );
}

#[test]
fn the_policy_bounds_come_before_the_limit() {
    let figured = limit(&policy(), &standing(), 0);
    let table = [
        (0, 0, EarnedWageRefusal::BadAmount),
        (-5, 0, EarnedWageRefusal::BadAmount),
        (99_999, 0, EarnedWageRefusal::BelowMinimum),
        (5_000_001, 0, EarnedWageRefusal::AboveMaximum),
        (200_000, 3, EarnedWageRefusal::TooManyInPeriod),
    ];
    for (amount, made, refusal) in table {
        assert_eq!(
            check_amount(&policy(), &figured, amount, made),
            Err(refusal),
            "{amount} after {made}"
        );
    }
    assert_eq!(check_amount(&policy(), &figured, 100_000, 2), Ok(()));
}

#[test]
fn the_fee_is_counted_in_what_pay_takes_back_when_the_employee_bears_it() {
    let mut fixed = Policy {
        fee_kind: FeeKind::Fixed,
        fee_value: 5_000,
        fee_bearer: FeeBearer::Employee,
        ..policy()
    };
    assert_eq!(fee_for(&fixed, 1_000_000), 5_000);
    assert_eq!(owed_for(&fixed, 1_000_000), 1_005_000);
    // Of a room of 2,000,000 the most that may be asked leaves room for the fee.
    assert_eq!(largest(&fixed, 2_000_000), 1_995_000);
    let figured = limit(&fixed, &standing(), 0);
    assert_eq!(check_amount(&fixed, &figured, 1_995_000, 0), Ok(()));
    assert_eq!(
        check_amount(&fixed, &figured, 1_995_001, 0),
        Err(EarnedWageRefusal::OverLimit)
    );

    fixed.fee_bearer = FeeBearer::Company;
    assert_eq!(owed_for(&fixed, 1_000_000), 1_000_000);
    assert_eq!(largest(&fixed, 2_000_000), 2_000_000);

    // 1% of 1,995,000 is 19,950; rounded half up to the rupiah.
    let percent = Policy {
        fee_kind: FeeKind::Percent,
        fee_value: 100,
        fee_bearer: FeeBearer::Employee,
        ..policy()
    };
    assert_eq!(fee_for(&percent, 1_995_000), 19_950);
    assert_eq!(fee_for(&percent, 150), 2);
    let most = largest(&percent, 2_000_000);
    assert!(
        owed_for(&percent, most) <= 2_000_000 && owed_for(&percent, most + 1) > 2_000_000,
        "{most}"
    );
}

#[test]
fn the_most_to_ask_is_never_more_than_the_policy_ceiling_or_below_nothing() {
    assert_eq!(largest(&policy(), 9_000_000), 5_000_000);
    assert_eq!(largest(&policy(), 0), 0);
    assert_eq!(largest(&policy(), -300), 0);
}

#[test]
fn terms_that_make_no_sense_are_not_kept() {
    assert_eq!(check_policy(&policy()), Ok(()));
    let table: [(&str, Policy); 8] = [
        (
            "cap over 100",
            Policy {
                percent_cap: 101,
                ..policy()
            },
        ),
        (
            "cap of nothing",
            Policy {
                percent_cap: 0,
                ..policy()
            },
        ),
        (
            "minimum above maximum",
            Policy {
                min_amount: 6_000_000,
                ..policy()
            },
        ),
        (
            "no withdrawals allowed",
            Policy {
                max_per_period: 0,
                ..policy()
            },
        ),
        (
            "a fee with no kind",
            Policy {
                fee_value: 100,
                ..policy()
            },
        ),
        (
            "a percent fee of 11%",
            Policy {
                fee_kind: FeeKind::Percent,
                fee_value: 1_100,
                ..policy()
            },
        ),
        (
            "a fixed fee of 2 million",
            Policy {
                fee_kind: FeeKind::Fixed,
                fee_value: 2_000_000,
                ..policy()
            },
        ),
        (
            "terms too long",
            Policy {
                terms_text: "x".repeat(2_001),
                ..policy()
            },
        ),
    ];
    for (name, bad) in table {
        assert_eq!(check_policy(&bad), Err(EarnedWageRefusal::BadPolicy), "{name}");
    }
}

#[test]
fn what_changes_the_terms_asks_for_a_new_agreement_and_what_does_not_leaves_it() {
    let held = policy();

    assert!(held.changes_terms(&Policy {
        percent_cap: 40,
        ..policy()
    }));
    assert!(held.changes_terms(&Policy {
        fee_kind: FeeKind::Fixed,
        fee_value: 1_000,
        ..policy()
    }));
    assert!(held.changes_terms(&Policy {
        fee_bearer: FeeBearer::Company,
        ..policy()
    }));
    assert!(held.changes_terms(&Policy {
        terms_text: "Syarat tambahan".to_owned(),
        ..policy()
    }));
    // The terms say the smallest and largest sum, how many a period, and how long one must have
    // worked, so each of them is something agreed to.
    for changed in [
        Policy {
            min_amount: 50_000,
            ..policy()
        },
        Policy {
            max_amount: 1_000_000,
            ..policy()
        },
        Policy {
            max_per_period: held.max_per_period + 1,
            ..policy()
        },
        Policy {
            min_service_months: held.min_service_months + 1,
            ..policy()
        },
    ] {
        assert!(held.changes_terms(&changed), "{changed:?}");
    }
    // What the terms do not say is not an agreement: the switch, the provider and its address, the
    // sandbox's answer, white space.
    assert!(!held.changes_terms(&Policy {
        terms_text: "   ".to_owned(),
        ..policy()
    }));
    assert!(!held.changes_terms(&Policy {
        enabled: !held.enabled,
        provider: ProviderKind::HttpV1,
        provider_url: Some("https://penyedia.example.test/ewa".to_owned()),
        has_secret: true,
        sandbox: Sandbox::Failed,
        ..policy()
    }));
}

#[test]
fn months_of_service_and_the_following_period_are_counted_on_the_calendar() {
    let day = |text: &str| text.parse().unwrap();

    assert_eq!(months_between(day("2026-11-14"), day("2026-12-14")), 1);
    assert_eq!(months_between(day("2026-11-15"), day("2026-12-14")), 0);
    assert_eq!(months_between(day("2024-03-01"), day("2026-12-14")), 33);
    assert_eq!(following("2026-12").as_deref(), Some("2027-01"));
    assert_eq!(following("2026-03").as_deref(), Some("2026-04"));
    assert_eq!(following("2026-13"), None);
    assert_eq!(following("bukan"), None);
}

#[test]
fn what_a_provider_answers_to_a_payment_is_paid_failed_or_not_known() {
    let paid = r#"{"contract":"hrms.earned_wage.provider.v1","status":"paid","provider_reference":"PRV-9"}"#;
    assert_eq!(
        parse_disbursed(200, paid),
        Disbursed::Paid {
            provider_reference: Some("PRV-9".to_owned())
        }
    );
    let refused = r#"{"contract":"hrms.earned_wage.provider.v1","status":"failed"}"#;
    assert_eq!(parse_disbursed(200, refused), Disbursed::Failed(ERROR_REFUSED));
    // A refusal that is final.
    assert_eq!(parse_disbursed(422, "rahasia"), Disbursed::Failed(ERROR_REFUSED));
    assert_eq!(parse_disbursed(403, ""), Disbursed::Failed(ERROR_REFUSED));
    // Everything else may mean the money went: it is not known.
    for (status, body) in [
        (500, ""),
        (502, "gateway"),
        (408, ""),
        (429, ""),
        (200, "bukan json"),
        (200, r#"{"status":"paid"}"#),
        (
            200,
            r#"{"contract":"hrms.earned_wage.provider.v1","status":"processing"}"#,
        ),
        (200, r#"{"contract":"lain","status":"paid"}"#),
    ] {
        assert!(
            matches!(parse_disbursed(status, body), Disbursed::Unknown(_)),
            "{status} {body}"
        );
    }
    assert_eq!(parse_disbursed(500, "x"), Disbursed::Unknown(ERROR_UNREADABLE));
}

#[test]
fn what_a_provider_answers_to_a_question_is_one_of_five() {
    let said = |status: &str| format!(r#"{{"contract":"hrms.earned_wage.provider.v1","status":"{status}"}}"#);

    assert!(matches!(parse_checked(200, &said("paid")), Checked::Paid { .. }));
    assert!(matches!(parse_checked(200, &said("failed")), Checked::Failed(_)));
    assert_eq!(parse_checked(200, &said("pending")), Checked::Pending);
    assert_eq!(parse_checked(200, &said("not_found")), Checked::NotFound);
    assert_eq!(parse_checked(404, ""), Checked::NotFound);
    assert!(matches!(parse_checked(200, &said("entah")), Checked::Unknown(_)));
    assert!(matches!(parse_checked(500, ""), Checked::Unknown(_)));
}
