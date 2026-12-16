//! The rules on requisitions, without a database.

use laravel::time::civil::Date;

use crate::domains::ats::{
    Action, Details, HiringReason, MAX_HEADCOUNT, MAX_SALARY, RequisitionRefusal, RequisitionStatus,
    can_change_headcount, next_status, numbered, validate, validate_range,
};

#[test]
fn every_pair_of_status_and_action_is_either_the_listed_move_or_refused() {
    use Action as A;
    use RequisitionStatus as S;
    let listed = [
        (S::Draft, A::Submit, S::Pending),
        (S::Pending, A::Approve, S::Approved),
        (S::Pending, A::Reject, S::Rejected),
        (S::Approved, A::Open, S::Open),
        (S::Open, A::Hold, S::OnHold),
        (S::OnHold, A::Resume, S::Open),
        (S::Open, A::Fill, S::Filled),
        (S::Open, A::Close, S::Closed),
        (S::OnHold, A::Close, S::Closed),
        (S::Draft, A::Cancel, S::Cancelled),
        (S::Pending, A::Cancel, S::Cancelled),
    ];

    for from in RequisitionStatus::ALL {
        for action in Action::ALL {
            let expected = listed
                .iter()
                .find(|(was, did, _)| (*was, *did) == (from, action))
                .map(|(_, _, to)| *to)
                .ok_or(RequisitionRefusal::BadStatus);
            assert_eq!(next_status(from, action), expected, "{from:?} {action:?}");
        }
    }
}

#[test]
fn a_salary_range_is_positive_and_the_right_way_round() {
    assert_eq!(validate_range(5_000_000, 8_000_000), Ok(()));
    assert_eq!(validate_range(8_000_000, 8_000_000), Ok(()));
    for (min, max) in [
        (8_000_000, 5_000_000),
        (0, 5_000_000),
        (5_000_000, 0),
        (0, 0),
        (-1, 5_000_000),
        (5_000_000, -1),
        (1, MAX_SALARY + 1),
    ] {
        assert_eq!(
            validate_range(min, max),
            Err(RequisitionRefusal::BadRange),
            "{min} {max}"
        );
    }
}

#[test]
fn a_headcount_is_never_nothing_nor_below_what_was_hired() {
    assert_eq!(can_change_headcount(3, 0), Ok(()));
    assert_eq!(can_change_headcount(3, 3), Ok(()));
    assert_eq!(can_change_headcount(MAX_HEADCOUNT, 0), Ok(()));
    assert_eq!(can_change_headcount(0, 0), Err(RequisitionRefusal::BadHeadcount));
    assert_eq!(
        can_change_headcount(MAX_HEADCOUNT + 1, 0),
        Err(RequisitionRefusal::BadHeadcount)
    );
    assert_eq!(can_change_headcount(2, 3), Err(RequisitionRefusal::BelowHired));
}

#[test]
fn a_number_names_the_year_and_the_order_in_it() {
    assert_eq!(numbered(2026, 7), "REQ-2026-0007");
    assert_eq!(numbered(2027, 12_345), "REQ-2027-12345");
}

fn details() -> Details {
    Details {
        title: "Tambahan kasir".to_owned(),
        department_id: None,
        position_title: "Kasir".to_owned(),
        headcount: 2,
        reason: HiringReason::Expansion,
        reason_note: String::new(),
        salary_min: 5_000_000,
        salary_max: 6_000_000,
        target_date: "2027-02-01".parse().unwrap(),
    }
}

#[test]
fn what_is_asked_for_is_checked_field_by_field() {
    let today: Date = "2026-12-14".parse().unwrap();
    assert_eq!(validate(&details(), today), Ok(()));
    assert_eq!(
        validate(
            &Details {
                target_date: today,
                ..details()
            },
            today
        ),
        Ok(())
    );

    type Change = fn(&mut Details);
    let refused: [(Change, RequisitionRefusal); 8] = [
        (|d| d.title = "  ".to_owned(), RequisitionRefusal::BadTitle),
        (|d| d.position_title = String::new(), RequisitionRefusal::BadPosition),
        (|d| d.headcount = 0, RequisitionRefusal::BadHeadcount),
        (|d| d.headcount = MAX_HEADCOUNT + 1, RequisitionRefusal::BadHeadcount),
        (|d| d.salary_min = 0, RequisitionRefusal::BadRange),
        (|d| d.salary_max = 1, RequisitionRefusal::BadRange),
        // "Other" says nothing by itself.
        (|d| d.reason = HiringReason::Other, RequisitionRefusal::BadReason),
        (
            |d| d.target_date = "2026-12-13".parse().unwrap(),
            RequisitionRefusal::BadDate,
        ),
    ];
    for (change, refusal) in refused {
        let mut asked = details();
        change(&mut asked);
        assert_eq!(validate(&asked, today), Err(refusal), "{asked:?}");
    }
}
