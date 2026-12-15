//! Which days someone is due to work.

use laravel::time::civil::{Date, date};

use crate::domains::attendance::{DayKind, Hours, RosterEntry, day_kind};

fn entry(day: Date, working: bool) -> RosterEntry {
    RosterEntry {
        id: 1,
        employee_id: 1,
        work_date: day,
        shift_id: working.then_some(1),
        hours: working.then_some(Hours {
            start_minute: 8 * 60,
            end_minute: 17 * 60,
            break_minutes: 60,
            tolerance_minutes: 0,
        }),
        alerted: false,
    }
}

#[test]
fn follows_the_tenants_week_when_nothing_is_rostered() {
    let (friday, saturday, sunday) = (date(2026, 12, 18), date(2026, 12, 19), date(2026, 12, 20));

    assert_eq!(day_kind(friday, &[], false, 5), DayKind::Workday);
    assert_eq!(day_kind(saturday, &[], false, 5), DayKind::RestDay);
    assert_eq!(day_kind(saturday, &[], false, 6), DayKind::Workday);
    assert_eq!(day_kind(sunday, &[], false, 6), DayKind::RestDay);
}

#[test]
fn a_rostered_day_overrides_the_week() {
    let (monday, sunday) = (date(2026, 12, 14), date(2026, 12, 20));
    let roster = [entry(sunday, true), entry(monday, false)];

    assert_eq!(day_kind(sunday, &roster, false, 5), DayKind::Workday);
    assert_eq!(day_kind(monday, &roster, false, 5), DayKind::RestDay);
}

#[test]
fn an_official_holiday_wins_over_both() {
    let friday = date(2026, 12, 25);

    assert_eq!(day_kind(friday, &[entry(friday, true)], true, 5), DayKind::Holiday);
}
