//! What a day amounts to, from what was due and what was punched.

use laravel::time::Timestamp;

use super::common::{MONDAY, at};
use crate::domains::attendance::{
    Away, Direction, Hours, Punched, Review, RosterEntry, Session, SessionStatus, Zone, evaluate, excuse,
};

fn due(hours: Option<Hours>) -> RosterEntry {
    RosterEntry {
        id: 1,
        employee_id: 1,
        work_date: MONDAY.parse().unwrap(),
        shift_id: hours.map(|_| 1),
        hours,
        alerted: false,
    }
}

fn morning() -> Hours {
    Hours {
        start_minute: 8 * 60,
        end_minute: 17 * 60,
        break_minutes: 60,
        tolerance_minutes: 10,
    }
}

fn punch(direction: Direction, time: &str, review: Review) -> Punched {
    Punched {
        direction,
        at: at(MONDAY, time),
        work_date: MONDAY.parse().unwrap(),
        entry_id: Some(1),
        review,
    }
}

fn day(entry: RosterEntry, punches: &[Punched], now: Timestamp) -> Session {
    let mut sessions = evaluate(&[entry], punches, now, Zone::Wib).unwrap();
    assert_eq!(sessions.len(), 1);

    sessions.remove(0)
}

#[test]
fn a_shift_not_yet_worked_is_upcoming_until_it_ends_then_absent() {
    let status = |now| day(due(Some(morning())), &[], at(MONDAY, now)).status;

    assert_eq!(status("07:00"), SessionStatus::Upcoming);
    assert_eq!(status("16:59"), SessionStatus::Upcoming);
    assert_eq!(status("17:00"), SessionStatus::Absent);
}

#[test]
fn a_clock_in_is_working_until_the_time_to_clock_out_has_passed() {
    let came = [punch(Direction::In, "08:00", Review::None)];
    let status = |now| day(due(Some(morning())), &came, at(MONDAY, now)).status;

    assert_eq!(status("23:00"), SessionStatus::Working);
    assert_eq!(status("23:01"), SessionStatus::MissingOut);
}

#[test]
fn both_punches_make_the_day_present() {
    let worked = [
        punch(Direction::In, "08:00", Review::Approved),
        punch(Direction::Out, "17:00", Review::None),
    ];

    let session = day(due(Some(morning())), &worked, at(MONDAY, "18:00"));

    assert_eq!(session.status, SessionStatus::Present);
    assert_eq!((session.late_minutes, session.early_minutes), (0, 0));
}

#[test]
fn a_rejected_punch_counts_for_nothing() {
    let refused = [punch(Direction::In, "08:00", Review::Rejected)];

    let session = day(due(Some(morning())), &refused, at(MONDAY, "18:00"));

    assert_eq!(session.status, SessionStatus::Absent);
    assert_eq!(session.clock_in, None);
}

#[test]
fn a_day_off_is_off() {
    assert_eq!(day(due(None), &[], at(MONDAY, "12:00")).status, SessionStatus::Off);
}

fn on_leave(punches: &[Punched], away: &[Away], now: &str) -> Session {
    let mut sessions = evaluate(&[due(Some(morning()))], punches, at(MONDAY, now), Zone::Wib).unwrap();
    let leave: Vec<_> = away.iter().map(|one| (MONDAY.parse().unwrap(), *one)).collect();
    excuse(&mut sessions, &leave, &[], Zone::Wib).unwrap();

    sessions.remove(0)
}

/// The shift runs from 08:00 to 17:00, so its middle is 12:30.
#[test]
fn half_a_day_of_leave_moves_what_was_due_to_the_middle_of_the_shift() {
    let came = |time| {
        [
            punch(Direction::In, time, Review::None),
            punch(Direction::Out, "17:00", Review::None),
        ]
    };
    let morning_off = |time| on_leave(&came(time), &[Away::FirstHalf], "18:00").late_minutes;
    assert_eq!(morning_off("12:40"), 0);
    assert_eq!(morning_off("12:41"), 11);

    let left = |time| {
        [
            punch(Direction::In, "08:00", Review::None),
            punch(Direction::Out, time, Review::None),
        ]
    };
    let afternoon_off = |time| on_leave(&left(time), &[Away::SecondHalf], "18:00").early_minutes;
    assert_eq!(afternoon_off("12:30"), 0);
    assert_eq!(afternoon_off("12:00"), 30);
}

#[test]
fn the_other_half_of_a_half_day_is_still_due() {
    assert_eq!(on_leave(&[], &[Away::FirstHalf], "18:00").status, SessionStatus::Absent);
    assert_eq!(
        on_leave(&[], &[Away::SecondHalf], "18:00").status,
        SessionStatus::Absent
    );
    let both = on_leave(&[], &[Away::FirstHalf, Away::SecondHalf], "18:00");
    assert_eq!(both.status, SessionStatus::OnLeave);

    let waiting = on_leave(&[], &[Away::FirstHalf], "09:00");
    assert!(!waiting.overdue(at(MONDAY, "12:40"), Zone::Wib).unwrap());
    assert!(waiting.overdue(at(MONDAY, "12:41"), Zone::Wib).unwrap());
}

#[test]
fn with_no_departure_a_later_arrival_is_read_as_one() {
    let taps = [
        punch(Direction::In, "07:55", Review::None),
        punch(Direction::In, "17:05", Review::None),
    ];

    let session = day(due(Some(morning())), &taps, at(MONDAY, "18:00"));

    assert_eq!(session.status, SessionStatus::Present);
    assert_eq!(session.clock_out, Some(at(MONDAY, "17:05")));
}

#[test]
fn without_a_shift_later_departures_lengthen_the_same_stretch() {
    let loose = |direction, time| Punched {
        entry_id: None,
        ..punch(direction, time, Review::None)
    };
    let taps = [
        loose(Direction::In, "08:00"),
        loose(Direction::Out, "12:00"),
        loose(Direction::Out, "17:00"),
    ];

    let sessions = evaluate(&[], &taps, at(MONDAY, "18:00"), Zone::Wib).unwrap();

    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].clock_in, Some(at(MONDAY, "08:00")));
    assert_eq!(sessions[0].clock_out, Some(at(MONDAY, "17:00")));
}
