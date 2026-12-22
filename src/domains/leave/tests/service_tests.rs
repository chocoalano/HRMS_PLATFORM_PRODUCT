//! The leave rules.

use laravel::time::civil::date;

use crate::domains::attendance::DayKind;
use crate::domains::leave::{
    Accrual, Days, EntryKind, Ineligible, LeaveType, LedgerEntry, TypeDetails, available, default_types, due, expiring,
    ineligibility, monthly_share, months_of_service, overlaps, working_days,
};

fn annual() -> LeaveType {
    LeaveType {
        id: 1,
        details: default_types().into_iter().next().expect("annual leave comes first"),
        archived: false,
    }
}

#[test]
fn counts_only_the_days_that_would_have_been_worked() {
    let days = [
        (date(2026, 12, 24), DayKind::Workday),
        (date(2026, 12, 25), DayKind::Holiday),
        (date(2026, 12, 26), DayKind::RestDay),
        (date(2026, 12, 28), DayKind::Workday),
    ];

    assert_eq!(working_days(&days), 2);
}

#[test]
fn counts_whole_months_of_service() {
    assert_eq!(months_of_service(date(2025, 12, 15), date(2026, 12, 14)), 11);
    assert_eq!(months_of_service(date(2025, 12, 14), date(2026, 12, 14)), 12);
    assert_eq!(months_of_service(date(2027, 1, 1), date(2026, 12, 14)), 0);
}

#[test]
fn annual_leave_is_twelve_days_after_twelve_months() {
    let annual = annual();
    let TypeDetails {
        paid,
        has_balance,
        default_days,
        ..
    } = annual.details.clone();
    let on = date(2026, 12, 14);

    assert!(paid && has_balance);
    assert_eq!(default_days, 12);
    assert_eq!(ineligibility(&annual, Some(date(2025, 12, 14)), None, on), None);
    assert_eq!(
        ineligibility(&annual, Some(date(2026, 1, 5)), None, on),
        Some(Ineligible::TooNew)
    );
    assert_eq!(ineligibility(&annual, None, None, on), Some(Ineligible::NoJoinDate));
}

#[test]
fn a_type_may_be_kept_for_some_kinds_of_agreement() {
    let mut kind = annual();
    kind.details.min_service_months = 0;
    kind.details.employment_types = vec!["permanent".to_owned()];
    let on = date(2026, 12, 14);

    assert_eq!(ineligibility(&kind, None, Some("permanent"), on), None);
    assert_eq!(
        ineligibility(&kind, None, Some("intern"), on),
        Some(Ineligible::Employment)
    );
    assert_eq!(ineligibility(&kind, None, None, on), Some(Ineligible::Employment));
}

#[test]
fn the_law_gives_paid_days_for_family_events() {
    let types = default_types();
    let days_of = |name: &str| {
        types
            .iter()
            .find(|one| one.name == name)
            .map(|one| (one.paid, one.has_balance, one.max_days))
    };

    assert_eq!(days_of("Menikah"), Some((true, false, Some(3))));
    assert_eq!(days_of("Istri melahirkan atau keguguran"), Some((true, false, Some(2))));
    assert_eq!(
        days_of("Anggota keluarga serumah meninggal"),
        Some((true, false, Some(1)))
    );
    assert!(
        types
            .iter()
            .any(|one| one.name == "Sakit" && one.needs_attachment && !one.has_balance)
    );
    assert!(types.iter().any(|one| !one.paid));
}

#[test]
fn days_asked_and_still_waiting_are_not_free() {
    assert_eq!(available(Days::whole(12), Days::whole(0)), Days::whole(12));
    assert_eq!(available(Days::whole(12), Days::whole(5)), Days::whole(7));
    assert_eq!(available(Days::whole(2), Days::whole(3)), Days::whole(-1));
}

#[test]
fn two_requests_may_not_share_a_day() {
    let asked = (date(2026, 12, 21), date(2026, 12, 23));

    assert!(overlaps(asked, (date(2026, 12, 23), date(2026, 12, 28))));
    assert!(overlaps(asked, (date(2026, 12, 14), date(2026, 12, 31))));
    assert!(!overlaps(asked, (date(2026, 12, 24), date(2026, 12, 28))));
}

#[test]
fn the_starting_set_bounds_maternity_and_names_every_bereavement_of_the_law() {
    let types = default_types();
    let maternity = types.iter().find(|one| one.name == "Melahirkan").unwrap();
    assert_eq!((maternity.max_days, maternity.needs_attachment), (Some(78), true));
    assert!(types.iter().any(|one| one.name.contains("menantu")));
}

#[test]
fn twelve_months_of_a_yearly_quota_make_it_exactly() {
    for quota in [12_u16, 10, 15, 1] {
        let year: Days = (1..=12).map(|month| monthly_share(quota, month)).sum();
        assert_eq!(year, Days::whole(i64::from(quota)), "{quota}");
    }
    assert_eq!(monthly_share(12, 1), Days::whole(1));
    // Ten a year: a half or a whole each month, never a sixth.
    assert_eq!(
        (monthly_share(10, 1), monthly_share(10, 2)),
        (Days::whole(1), Days::halves(1))
    );
}

fn carrying(max: Option<u16>, expiry_month: Option<u8>) -> LeaveType {
    let mut kind = annual();
    kind.details.carry_max = max;
    kind.details.carry_expiry_month = expiry_month;
    kind.details.carry_since = Some(date(2026, 6, 1));

    kind
}

fn moved(kind: EntryKind, days: i64, on: laravel::time::civil::Date, period: Option<&str>) -> LedgerEntry {
    LedgerEntry {
        employee_id: 1,
        leave_type_id: 1,
        kind,
        days: Days::whole(days),
        effective_on: on,
        period: period.map(str::to_owned),
        request_id: None,
        note: None,
        recorded_by_sub: "sub".to_owned(),
    }
}

fn owed(kind: &LeaveType, book: &[LedgerEntry], on: laravel::time::civil::Date) -> Vec<(String, Days)> {
    due(kind, book, on, true, &[])
        .into_iter()
        .map(|one| (one.period, one.days))
        .collect()
}

#[test]
fn what_is_carried_over_the_year_is_capped_and_then_expires_unless_used() {
    let kind = carrying(Some(6), Some(3));
    let granted = moved(EntryKind::Grant, 10, date(2026, 12, 14), None);

    // Nothing before the year turns.
    assert!(owed(&kind, std::slice::from_ref(&granted), date(2026, 12, 31)).is_empty());
    assert_eq!(
        owed(&kind, std::slice::from_ref(&granted), date(2027, 1, 1)),
        [("carry-cap:2027".to_owned(), Days::whole(-4))]
    );

    let mut book = vec![
        granted,
        moved(EntryKind::Expiry, -4, date(2027, 1, 1), Some("carry-cap:2027")),
        moved(EntryKind::Used, -2, date(2027, 2, 10), None),
    ];
    assert_eq!(
        expiring(&kind, &book, date(2027, 3, 31)),
        Some((Days::whole(4), date(2027, 3, 31)))
    );
    assert!(owed(&kind, &book, date(2027, 3, 31)).is_empty());
    assert_eq!(
        owed(&kind, &book, date(2027, 4, 1)),
        [("carry-expiry:2027".to_owned(), Days::whole(-4))]
    );
    book.push(moved(
        EntryKind::Expiry,
        -4,
        date(2027, 4, 1),
        Some("carry-expiry:2027"),
    ));
    assert!(owed(&kind, &book, date(2027, 6, 1)).is_empty());
    assert_eq!(expiring(&kind, &book, date(2027, 6, 1)), None);
}

#[test]
fn rules_set_during_a_year_wait_for_the_next_one() {
    let mut kind = carrying(Some(0), None);
    kind.details.carry_since = Some(date(2027, 1, 5));
    let book = [moved(EntryKind::Grant, 10, date(2026, 12, 14), None)];

    assert!(owed(&kind, &book, date(2027, 6, 1)).is_empty());
    assert_eq!(
        owed(&kind, &book, date(2028, 1, 1)),
        [("carry-cap:2028".to_owned(), Days::whole(-10))]
    );
}

#[test]
fn an_automatic_quota_is_given_once_a_period_from_when_it_starts() {
    let mut kind = annual();
    kind.details.accrual = Accrual::Yearly;
    kind.details.accrues_from = Some(date(2027, 1, 1));

    assert!(owed(&kind, &[], date(2026, 12, 31)).is_empty());
    assert_eq!(
        owed(&kind, &[], date(2027, 5, 3)),
        [("accrual:2027".to_owned(), Days::whole(12))]
    );
    let given = [moved(EntryKind::Grant, 12, date(2027, 1, 1), Some("accrual:2027"))];
    assert!(owed(&kind, &given, date(2027, 12, 31)).is_empty());

    kind.details.accrual = Accrual::Monthly;
    kind.details.accrues_from = Some(date(2027, 2, 14));
    assert_eq!(
        owed(&kind, &[], date(2027, 2, 14)),
        [("accrual:2027-02".to_owned(), Days::whole(1))]
    );
    assert!(due(&kind, &[], date(2027, 2, 14), false, &[]).is_empty());
}

#[test]
fn a_year_whose_quota_changes_how_it_arrives_is_given_once() {
    let mut kind = annual();
    kind.details.accrual = Accrual::Monthly;
    kind.details.accrues_from = Some(date(2027, 6, 1));
    let whole = [moved(EntryKind::Grant, 12, date(2027, 1, 1), Some("accrual:2027"))];
    assert!(owed(&kind, &whole, date(2027, 6, 1)).is_empty());

    kind.details.accrual = Accrual::Yearly;
    let months: Vec<_> = (1..=5)
        .map(|month| {
            let period = format!("accrual:2027-{month:02}");
            moved(EntryKind::Grant, 1, date(2027, month, 1), Some(&period))
        })
        .collect();
    assert_eq!(
        owed(&kind, &months, date(2027, 6, 1)),
        [("accrual:2027".to_owned(), Days::whole(7))]
    );
}
