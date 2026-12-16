//! The rules on offers, without a database.

use laravel::time::civil::Date;

use crate::domains::ats::{
    MAX_SALARY, OfferAction, OfferRefusal, OfferStatus, OfferTerms, needs_approval, next_offer_status, offer_lapsed,
    reminder_due, stays_on_merge, validate_offer,
};

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

#[test]
fn every_pair_of_status_and_action_is_either_the_listed_move_or_refused() {
    use OfferAction as A;
    use OfferStatus as S;
    let listed = [
        (S::Draft, A::Submit, S::PendingApproval),
        (S::Draft, A::Send, S::Sent),
        (S::Draft, A::Withdraw, S::Withdrawn),
        (S::PendingApproval, A::Approve, S::Approved),
        // Turned down, it goes back to be changed.
        (S::PendingApproval, A::Reject, S::Draft),
        (S::PendingApproval, A::Withdraw, S::Withdrawn),
        (S::Approved, A::Send, S::Sent),
        (S::Approved, A::Withdraw, S::Withdrawn),
        (S::Sent, A::Accept, S::Accepted),
        (S::Sent, A::Decline, S::Declined),
        (S::Sent, A::GiveUp, S::NoResponse),
        (S::Sent, A::Expire, S::Expired),
        (S::Sent, A::Withdraw, S::Withdrawn),
        (S::Accepted, A::Withdraw, S::Withdrawn),
    ];

    for from in OfferStatus::ALL {
        for action in OfferAction::ALL {
            let expected = listed
                .iter()
                .find(|(was, did, _)| (*was, *did) == (from, action))
                .map(|(_, _, to)| *to)
                .ok_or(OfferRefusal::BadStatus);
            assert_eq!(next_offer_status(from, action), expected, "{from:?} {action:?}");
        }
    }
}

#[test]
fn an_offer_is_live_until_it_is_answered_no_expired_or_withdrawn() {
    use OfferStatus as S;
    let live: Vec<S> = OfferStatus::ALL.into_iter().filter(|one| one.live()).collect();

    assert_eq!(live, [S::Draft, S::PendingApproval, S::Approved, S::Sent, S::Accepted]);
}

#[test]
fn only_pay_above_the_maximum_needs_a_second_approval() {
    assert!(!needs_approval(5_999_999, 6_000_000));
    assert!(!needs_approval(6_000_000, 6_000_000));
    assert!(needs_approval(6_000_001, 6_000_000));
}

#[test]
fn what_an_offer_says_is_within_reason() {
    let today = day("2026-12-14");
    let sound = OfferTerms {
        job_title: "Kasir".to_owned(),
        salary: 5_500_000,
        start_date: day("2027-01-04"),
        expires_on: day("2026-12-21"),
        template_id: 1,
    };
    assert_eq!(validate_offer(&sound, today), Ok(()));
    // Both may be today.
    let today_only = OfferTerms {
        start_date: today,
        expires_on: today,
        ..sound.clone()
    };
    assert_eq!(validate_offer(&today_only, today), Ok(()));

    let cases = [
        (
            OfferTerms {
                job_title: "  ".to_owned(),
                ..sound.clone()
            },
            OfferRefusal::BadTitle,
        ),
        (
            OfferTerms {
                job_title: "x".repeat(151),
                ..sound.clone()
            },
            OfferRefusal::BadTitle,
        ),
        (
            OfferTerms {
                salary: 0,
                ..sound.clone()
            },
            OfferRefusal::BadSalary,
        ),
        (
            OfferTerms {
                salary: -1,
                ..sound.clone()
            },
            OfferRefusal::BadSalary,
        ),
        (
            OfferTerms {
                salary: MAX_SALARY + 1,
                ..sound.clone()
            },
            OfferRefusal::BadSalary,
        ),
        (
            OfferTerms {
                start_date: day("2026-12-13"),
                ..sound.clone()
            },
            OfferRefusal::BadStart,
        ),
        (
            OfferTerms {
                expires_on: day("2026-12-13"),
                ..sound.clone()
            },
            OfferRefusal::BadExpiry,
        ),
    ];
    for (terms, refusal) in cases {
        assert_eq!(validate_offer(&terms, today), Err(refusal), "{terms:?}");
    }
}

#[test]
fn an_offer_holds_through_its_last_day_and_is_reminded_of_two_days_before() {
    let expires = day("2026-12-20");

    assert!(!offer_lapsed(expires, day("2026-12-20")));
    assert!(offer_lapsed(expires, day("2026-12-21")));

    assert!(!reminder_due(expires, day("2026-12-17")));
    assert!(reminder_due(expires, day("2026-12-18")));
    // A day the job missed is made up for.
    assert!(reminder_due(expires, day("2026-12-19")));
    assert!(reminder_due(expires, day("2026-12-20")));
    assert!(!reminder_due(expires, day("2026-12-21")));
}

#[test]
fn of_two_live_offers_made_one_the_further_one_stays_and_between_equals_the_newer() {
    use OfferStatus as S;
    let order = [S::Draft, S::PendingApproval, S::Approved, S::Sent, S::Accepted];
    for (at, mine) in order.iter().enumerate() {
        for (other_at, other) in order.iter().enumerate() {
            // (status, when it was made)
            assert_eq!(
                stays_on_merge((*mine, 1), (*other, 2)),
                at > other_at,
                "{mine:?} against a newer {other:?}"
            );
            assert_eq!(
                stays_on_merge((*mine, 2), (*other, 1)),
                at >= other_at,
                "{mine:?} against an older {other:?}"
            );
        }
    }
}
