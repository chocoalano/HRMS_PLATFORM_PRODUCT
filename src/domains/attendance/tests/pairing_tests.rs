//! What each tap on a machine stands for, without a database.

use laravel::time::Timestamp;

use super::common::{MONDAY, at};
use crate::domains::attendance::{
    Cell, Column, Connection, DateOrder, Direction, DirectionMode, Hours, LogMapping, LogRow, MachinePin, MappingFault,
    Placed, Point, Punch, Review, RosterEntry, Source, StatusColumn, Tap, TimeColumns, Verdict, Zone, holder, place,
};

const TUESDAY: &str = "2026-12-15";

fn shift(id: u64, day: &str, start: u16, end: u16) -> RosterEntry {
    RosterEntry {
        id,
        employee_id: 1,
        work_date: day.parse().unwrap(),
        shift_id: Some(id),
        hours: Some(Hours {
            start_minute: start * 60,
            end_minute: end * 60,
            break_minutes: 0,
            tolerance_minutes: 10,
        }),
        alerted: false,
    }
}

fn taps(times: &[(&str, &str)]) -> Vec<Tap> {
    times
        .iter()
        .enumerate()
        .map(|(line, (day, time))| Tap {
            line,
            at: at(day, time),
            direction: None,
        })
        .collect()
}

fn placed(times: &[(&str, &str)], entries: &[RosterEntry]) -> Vec<(Timestamp, Verdict)> {
    place(taps(times), entries, &[], &[], Zone::Wib)
        .unwrap()
        .into_iter()
        .map(|(tap, verdict)| (tap.at, verdict))
        .collect()
}

/// `>` for arriving and `<` for leaving, with the shift and the day of the month it counts for.
fn read(times: &[(&str, &str)], entries: &[RosterEntry]) -> Vec<String> {
    placed(times, entries)
        .into_iter()
        .map(|(_, verdict)| match verdict {
            Verdict::Take(Placed {
                direction,
                work_date,
                entry_id,
            }) => {
                let way = if direction == Direction::In { ">" } else { "<" };
                let shift = entry_id.map_or_else(|| "-".to_owned(), |id| id.to_string());

                format!("{way}{shift}@{}", work_date.day())
            }
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn taps_three_minutes_apart_or_closer_are_one() {
    let entries = [shift(1, MONDAY, 8, 17)];
    let mut close = taps(&[(MONDAY, "08:00"), (MONDAY, "08:03"), (MONDAY, "08:07")]);
    close.push(Tap {
        line: 3,
        at: at(MONDAY, "08:00"),
        direction: None,
    });

    let verdicts: Vec<Verdict> = place(close, &entries, &[], &[], Zone::Wib)
        .unwrap()
        .into_iter()
        .map(|(_, verdict)| verdict)
        .collect();

    assert!(matches!(verdicts[0], Verdict::Take(_)));
    assert_eq!(verdicts[1], Verdict::Duplicate);
    assert_eq!(verdicts[2], Verdict::Ignored);
    assert!(matches!(verdicts[3], Verdict::Take(_)));
}

#[test]
fn a_tap_right_after_clocking_in_elsewhere_is_not_a_departure() {
    let entries = [shift(1, MONDAY, 8, 17)];
    let on_a_phone = Punch {
        id: 1,
        employee_id: 1,
        direction: Direction::In,
        source: Source::Api,
        received_at: at(MONDAY, "07:55"),
        arrived_at: at(MONDAY, "07:55"),
        device_at: None,
        work_date: MONDAY.parse().unwrap(),
        roster_entry_id: Some(1),
        site_id: 1,
        point: Point {
            latitude: 0.0,
            longitude: 0.0,
        },
        accuracy_m: None,
        distance_m: 0,
        outside: false,
        unscheduled: false,
        low_accuracy: false,
        mocked: false,
        connection: Connection::new([203, 0, 113, 10].into(), None, None),
        on_network: None,
        kiosk_id: None,
        face: None,
        reason: None,
        review: Review::None,
        selfie_path: None,
        client_key: "phone".to_owned(),
    };
    let day = taps(&[(MONDAY, "07:56"), (MONDAY, "17:00")]);

    let verdicts: Vec<Verdict> = place(day, &entries, &[on_a_phone], &[], Zone::Wib)
        .unwrap()
        .into_iter()
        .map(|(_, verdict)| verdict)
        .collect();

    assert_eq!(verdicts[0], Verdict::Ignored);
    assert!(matches!(
        verdicts[1],
        Verdict::Take(Placed {
            direction: Direction::Out,
            ..
        })
    ));
}

#[test]
fn lunch_taps_leave_the_first_as_arrival_and_the_last_as_departure() {
    let entries = [shift(1, MONDAY, 8, 17)];
    let day = [
        (MONDAY, "17:00"),
        (MONDAY, "12:00"),
        (MONDAY, "07:55"),
        (MONDAY, "13:00"),
    ];

    assert_eq!(read(&day, &entries), [">1@14", "<1@14", "<1@14", "<1@14"]);
}

#[test]
fn a_tap_between_two_shifts_goes_to_the_nearer_edge() {
    // A night shift ending at 06:00, and a morning shift from 08:00 whose window already holds it.
    let entries = [shift(1, MONDAY, 22, 6), shift(2, TUESDAY, 8, 16)];
    let times = [
        (MONDAY, "21:50"),
        (TUESDAY, "06:05"),
        (TUESDAY, "07:55"),
        (TUESDAY, "16:05"),
    ];

    assert_eq!(read(&times, &entries), [">1@14", "<1@14", ">2@15", "<2@15"]);
}

#[test]
fn the_two_halves_of_a_split_shift_keep_their_own_taps() {
    let entries = [shift(1, MONDAY, 8, 12), shift(2, MONDAY, 13, 17)];
    let times = [
        (MONDAY, "07:55"),
        (MONDAY, "12:05"),
        (MONDAY, "12:55"),
        (MONDAY, "17:05"),
    ];

    assert_eq!(read(&times, &entries), [">1@14", "<1@14", ">2@14", "<2@14"]);
}

#[test]
fn a_tap_alone_past_the_middle_of_a_shift_is_a_departure() {
    let entries = [shift(1, MONDAY, 8, 17)];

    assert_eq!(read(&[(MONDAY, "17:02")], &entries), ["<1@14"]);
    assert_eq!(read(&[(MONDAY, "11:00")], &entries), [">1@14"]);
    // Two late taps are an arrival and a departure.
    assert_eq!(
        read(&[(MONDAY, "13:00"), (MONDAY, "17:02")], &entries),
        [">1@14", "<1@14"]
    );
}

#[test]
fn without_a_roster_night_work_is_joined_and_a_forgotten_tap_does_not_spread() {
    let night = [(MONDAY, "22:00"), (TUESDAY, "06:00")];
    assert_eq!(read(&night, &[]), [">-@14", "<-@14"]);

    let overtime = [(MONDAY, "08:00"), (TUESDAY, "00:30"), (TUESDAY, "08:00")];
    assert_eq!(read(&overtime, &[]), [">-@14", "<-@14", ">-@15"]);

    // Only the departure was tapped on Monday: Tuesday morning starts its own day.
    let forgotten = [(MONDAY, "17:00"), (TUESDAY, "07:55"), (TUESDAY, "17:00")];
    assert_eq!(read(&forgotten, &[]), [">-@14", ">-@15", "<-@15"]);
}

#[test]
fn a_session_opened_after_the_days_work_is_not_closed_by_the_next_day() {
    let entries = [shift(1, MONDAY, 8, 17)];
    let worked = [(MONDAY, "08:00"), (MONDAY, "17:00"), (MONDAY, "23:30")];

    let next_morning = [&worked[..], &[(TUESDAY, "08:00"), (TUESDAY, "17:00")]].concat();
    assert_eq!(
        read(&next_morning, &entries),
        [">1@14", "<1@14", ">-@14", ">-@15", "<-@15"]
    );
    let past_midnight = [&worked[..], &[(TUESDAY, "00:30")]].concat();
    assert_eq!(read(&past_midnight, &entries), [">1@14", "<1@14", ">-@14", ">-@15"]);

    let same_day = [&worked[..], &[(MONDAY, "23:45")]].concat();
    assert_eq!(read(&same_day, &entries), [">1@14", "<1@14", ">-@14", "<-@14"]);
}

#[test]
fn a_pin_is_matched_by_its_value_only_when_one_person_has_it() {
    let pins = |list: &[&str]| -> Vec<MachinePin> {
        list.iter()
            .enumerate()
            .map(|(id, pin)| MachinePin {
                employee_id: id as u64,
                pin: (*pin).to_owned(),
            })
            .collect()
    };
    let found = |list: &[&str], pin: &str| holder(&pins(list), pin).map(|one| one.employee_id);

    assert_eq!(found(&["0012"], "12"), Some(0));
    assert_eq!(found(&["0012", "12"], "12"), Some(1));
    assert_eq!(found(&["012", "0012"], "12"), None);
    assert_eq!(found(&["A12"], "12"), None);
}

#[test]
fn a_mapping_reads_the_ways_machines_write_times() {
    let mapping = |order| LogMapping {
        header_row: false,
        pin: Column::At(0),
        time: TimeColumns {
            date: Column::At(1),
            clock: None,
            order,
        },
        zone: Some(Zone::Wita),
        status: Some(StatusColumn {
            column: Column::At(2),
            arriving: vec!["C/In".to_owned()],
            leaving: vec!["C/Out".to_owned()],
        }),
        direction: DirectionMode::Column,
    };
    let row = |cells: &[&str]| LogRow {
        line: 1,
        cells: cells.iter().map(|cell| Cell::Text((*cell).to_owned())).collect(),
    };
    let one = |order, when: &str, status: &str| {
        mapping(order)
            .read(&[row(&["7", when, status])], Zone::Wib)
            .unwrap()
            .remove(0)
    };

    // 08:00 by a clock in WITA is 07:00 in Jakarta.
    let expected = at(MONDAY, "07:00");
    for (order, when) in [
        (DateOrder::Dmy, "14/12/2026 08:00"),
        (DateOrder::Dmy, "14-12-26 08.00.00"),
        (DateOrder::Ymd, "2026-12-14T08:00:00"),
        (DateOrder::Mdy, "12/14/2026 8:00 AM"),
    ] {
        assert_eq!(one(order, when, "C/In").unwrap().at, expected, "{when}");
    }
    assert_eq!(
        one(DateOrder::Dmy, "14/12/2026 16:00", "c/out").unwrap().direction,
        Some(Direction::Out)
    );
    assert_eq!(one(DateOrder::Dmy, "14/12/2026 16:00", "").unwrap().direction, None);
    assert!(one(DateOrder::Dmy, "14/12/2026 16:00", "lembur").is_err());
    assert!(one(DateOrder::Dmy, "12/14/2026 16:00", "C/In").is_err());
    assert!(one(DateOrder::Dmy, "14/12/2026", "C/In").is_err());

    let mut named = mapping(DateOrder::Dmy);
    named.pin = Column::Named("NIK".to_owned());
    let rows = [row(&["7", "x", "y"])];
    assert_eq!(
        named.read(&rows, Zone::Wib).unwrap_err(),
        MappingFault::NamedWithoutHeader
    );
}
