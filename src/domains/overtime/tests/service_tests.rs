//! The overtime rules of PP 35/2021.

use laravel::time::Timestamp;
use laravel::time::civil::date;

use crate::domains::attendance::DayKind;
use crate::domains::overtime::OvertimeRefusal;
use crate::domains::overtime::{
    DayType, Flag, counted, day_type, limit_refusal, minutes_between, weighted_half_minutes,
};

/// Half units of an hour's wage, so that 1.5 times stays a whole number.
fn times_two(day: DayType, hours: u32) -> u32 {
    weighted_half_minutes(day, hours * 60) / 60
}

#[test]
fn a_working_day_pays_the_first_hour_at_one_and_a_half() {
    assert_eq!(times_two(DayType::Workday, 1), 3);
    assert_eq!(times_two(DayType::Workday, 3), 3 + 4 + 4);
    assert_eq!(weighted_half_minutes(DayType::Workday, 90), 60 * 3 + 30 * 4);
}

#[test]
fn a_day_off_in_a_five_day_week_steps_at_the_ninth_and_tenth_hour() {
    assert_eq!(times_two(DayType::RestFive, 8), 8 * 4);
    assert_eq!(times_two(DayType::RestFive, 9), 8 * 4 + 6);
    assert_eq!(times_two(DayType::RestFive, 12), 8 * 4 + 6 + 3 * 8);
}

#[test]
fn a_day_off_in_a_six_day_week_steps_an_hour_earlier() {
    assert_eq!(times_two(DayType::RestSix, 8), 7 * 4 + 6);
    assert_eq!(times_two(DayType::RestSix, 11), 7 * 4 + 6 + 3 * 8);
    assert_eq!(times_two(DayType::ShortHoliday, 6), 5 * 4 + 6);
    assert_eq!(times_two(DayType::ShortHoliday, 9), 5 * 4 + 6 + 3 * 8);
}

#[test]
fn the_kind_of_day_picks_the_table() {
    let (friday, saturday) = (date(2026, 12, 25), date(2026, 12, 26));

    assert_eq!(day_type(DayKind::Workday, friday, 5), DayType::Workday);
    assert_eq!(day_type(DayKind::RestDay, saturday, 5), DayType::RestFive);
    assert_eq!(day_type(DayKind::Holiday, friday, 6), DayType::RestSix);
    assert_eq!(day_type(DayKind::Holiday, saturday, 6), DayType::ShortHoliday);
    assert_eq!(day_type(DayKind::Holiday, saturday, 5), DayType::RestFive);
}

#[test]
fn an_end_before_the_start_is_the_next_day() {
    assert_eq!(minutes_between(17 * 60, 20 * 60), 180);
    assert_eq!(minutes_between(22 * 60, 2 * 60), 240);
    assert_eq!(minutes_between(9 * 60, 9 * 60), 0);
}

#[test]
fn working_days_are_limited_to_four_hours_a_day_and_eighteen_a_week() {
    assert_eq!(limit_refusal(DayType::Workday, 240, 0, 0), None);
    assert_eq!(
        limit_refusal(DayType::Workday, 60, 200, 200),
        Some(OvertimeRefusal::DayLimit)
    );
    assert_eq!(
        limit_refusal(DayType::Workday, 120, 0, 1000),
        Some(OvertimeRefusal::WeekLimit)
    );
    assert_eq!(limit_refusal(DayType::RestFive, 600, 0, 1080), None);
}

#[test]
fn pays_the_shorter_of_what_was_approved_and_what_attendance_saw() {
    let at = |time: &str| format!("2026-12-14T{time}:00Z").parse::<Timestamp>().unwrap();
    let window = (at("10:00"), at("13:00"));

    assert_eq!(counted(window, Some(at("01:00")), Some(at("12:00"))), (120, None));
    assert_eq!(counted(window, Some(at("01:00")), Some(at("15:00"))), (180, None));
    assert_eq!(counted(window, Some(at("11:00")), Some(at("12:30"))), (90, None));
    assert_eq!(counted(window, Some(at("01:00")), Some(at("09:00"))), (0, None));
    assert_eq!(counted(window, Some(at("01:00")), None), (180, Some(Flag::NoClockOut)));
    assert_eq!(counted(window, None, None), (0, Some(Flag::NoAttendance)));
}
