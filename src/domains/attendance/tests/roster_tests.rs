//! Who is due when.

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::common::{HR, MONDAY, Person, SELF, at, employee, link, punched, reports_to};
use crate::domains::attendance::{Hours, Zone};
use crate::testing::fixtures::{create, platform};

const WEEK: &str = "/attendance/roster?week=2026-12-14";

fn morning() -> Value {
    json!({ "code": "PAGI", "name": "Pagi", "starts": "08:00", "ends": "17:00",
        "break_minutes": 60, "tolerance_minutes": 10 })
}

async fn prop(app: &Application, person: &Person, path: &str, name: &str) -> Vec<Value> {
    let response = person.get(app, path).await;

    response
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .and_then(Value::as_array)
        .cloned()
        .unwrap()
}

/// Adds the shift and returns its id.
pub async fn shift(app: &Application, hr: &Person, body: Value) -> u64 {
    hr.post(app, "/attendance/shifts", body.clone()).await.assert_redirect();
    let shifts = prop(app, hr, "/attendance/setup", "shifts").await;

    shifts
        .iter()
        .find(|one| one["code"] == body["code"])
        .and_then(|one| one["id"].as_u64())
        .unwrap()
}

fn weekdays(employees: &[u64], shift: impl ToString) -> Value {
    json!({ "employee_ids": employees, "from": MONDAY, "to": "2026-12-20", "weekdays": [1, 2, 3, 4, 5],
        "shift": shift.to_string() })
}

#[test]
fn a_shift_past_midnight_belongs_to_the_day_it_starts() {
    let night = Hours {
        start_minute: 22 * 60,
        end_minute: 6 * 60,
        break_minutes: 0,
        tolerance_minutes: 0,
    };

    let (from, to) = night.bounds(MONDAY.parse().unwrap(), Zone::Wib).unwrap();

    assert!(night.overnight());
    assert_eq!(from, at(MONDAY, "22:00"));
    assert_eq!(to, at("2026-12-15", "06:00"));
}

#[laravel::test(app = create)]
async fn hr_fills_a_week_for_several_people_at_once(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;
    let morning = shift(&app, &hr, morning()).await;

    hr.post(&app, "/attendance/roster", weekdays(&[andi.id, bela.id], morning))
        .await
        .assert_redirect();

    let entries = prop(&app, &hr, WEEK, "entries").await;
    assert_eq!(entries.len(), 10);
    assert_eq!(entries[0]["label"], "Pagi 08:00–17:00");

    // A day off takes the place of the shift.
    let off = json!({ "employee_ids": [andi.id], "from": MONDAY, "to": MONDAY, "weekdays": [1], "shift": "off" });
    hr.post(&app, "/attendance/roster", off).await.assert_redirect();
    let entries = prop(&app, &hr, WEEK, "entries").await;
    let monday: Vec<&str> = entries
        .iter()
        .filter(|one| one["employee_id"] == andi.id && one["date"] == MONDAY)
        .map(|one| one["label"].as_str().unwrap())
        .collect();
    assert_eq!(monday, ["Libur"]);
}

#[laravel::test(app = create)]
async fn filling_a_day_again_replaces_the_shift_unless_it_is_a_split(app: Application) {
    app.travel_to(at(MONDAY, "06:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let part = |code: &str, name: &str, starts: &str, ends: &str| {
        json!({ "code": code, "name": name, "starts": starts, "ends": ends,
            "break_minutes": 0, "tolerance_minutes": 0 })
    };
    let early = shift(&app, &hr, part("PAGI", "Pagi", "07:00", "15:00")).await;
    let late = shift(&app, &hr, part("SIANG", "Siang", "15:00", "23:00")).await;
    let monday = |shift: u64, split: bool| {
        json!({ "employee_ids": [andi.id], "from": MONDAY, "to": MONDAY, "weekdays": [1],
            "shift": shift.to_string(), "split": split })
    };
    let labels = async || {
        prop(&app, &hr, WEEK, "entries")
            .await
            .iter()
            .map(|one| one["label"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };

    for shift in [early, late] {
        hr.post(&app, "/attendance/roster", monday(shift, false))
            .await
            .assert_redirect();
    }
    assert_eq!(labels().await, ["Siang 15:00–23:00"]);

    hr.post(&app, "/attendance/roster", monday(early, true))
        .await
        .assert_redirect();
    assert_eq!(labels().await, ["Pagi 07:00–15:00", "Siang 15:00–23:00"]);

    // Naming one of the two without asking for a split leaves that one alone.
    hr.post(&app, "/attendance/roster", monday(early, false))
        .await
        .assert_redirect();
    assert_eq!(labels().await, ["Pagi 07:00–15:00"]);
}

#[laravel::test(app = create)]
async fn two_shifts_that_overlap_are_refused_and_nothing_is_written(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let bela = employee("E-2", "Bela").await;
    let morning = shift(&app, &hr, morning()).await;
    let night = shift(
        &app,
        &hr,
        json!({ "code": "MALAM", "name": "Malam", "starts": "22:00", "ends": "09:00",
            "break_minutes": 0, "tolerance_minutes": 0 }),
    )
    .await;
    let monday = |who: &[u64], shift: u64| json!({ "employee_ids": who, "from": MONDAY, "to": MONDAY, "weekdays": [1], "shift": shift.to_string() });
    hr.post(&app, "/attendance/roster", monday(&[bela.id], night))
        .await
        .assert_redirect();

    // Bela's night runs into Tuesday morning; neither of them gets it.
    let tuesday = json!({ "employee_ids": [andi.id, bela.id], "from": "2026-12-15", "to": "2026-12-15",
        "weekdays": [2], "shift": morning.to_string() });
    hr.post(&app, "/attendance/roster", tuesday)
        .await
        .assert_redirect_back_with_errors(&["shift"]);

    assert_eq!(prop(&app, &hr, WEEK, "entries").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_manager_arranges_only_their_own_reports(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    let boss = employee("E-1", "Budi").await;
    let andi = employee("E-2", "Andi").await;
    let cici = employee("E-3", "Cici").await;
    link(boss.id, "sub-budi").await;
    reports_to(andi.id, boss.id, "2026-12-01").await;
    let morning = shift(&app, &hr, morning()).await;

    budi.post(&app, "/attendance/roster", weekdays(&[andi.id], morning))
        .await
        .assert_redirect();
    budi.post(&app, "/attendance/roster", weekdays(&[cici.id], morning))
        .await
        .assert_forbidden();

    let people = prop(&app, &budi, WEEK, "people").await;
    let names: Vec<&str> = people.iter().map(|one| one["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Andi"]);
    assert_eq!(prop(&app, &budi, WEEK, "entries").await.len(), 5);
    budi.get(&app, "/attendance/setup").await.assert_forbidden();
}

#[laravel::test(app = create)]
async fn copying_last_week_fills_the_same_weekdays(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let morning = shift(&app, &hr, morning()).await;
    hr.post(&app, "/attendance/roster", weekdays(&[andi.id], morning))
        .await
        .assert_redirect();

    let copy = json!({ "week": "2026-12-21", "employee_ids": [andi.id] });
    hr.post(&app, "/attendance/roster-copies", copy.clone())
        .await
        .assert_redirect();
    hr.post(&app, "/attendance/roster-copies", copy).await.assert_redirect();

    let next = prop(&app, &hr, "/attendance/roster?week=2026-12-23", "entries").await;
    let days: Vec<&str> = next.iter().map(|one| one["date"].as_str().unwrap()).collect();
    assert_eq!(
        days,
        ["2026-12-21", "2026-12-22", "2026-12-23", "2026-12-24", "2026-12-25"]
    );
}

/// What is copied is which shift is worked on which day; the hours are the shift's own, as they are
/// now.
#[laravel::test(app = create)]
async fn copying_last_week_takes_each_shifts_hours_as_they_are_now(app: Application) {
    app.travel_to(at(MONDAY, "06:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let id = shift(&app, &hr, morning()).await;
    hr.post(&app, "/attendance/roster", weekdays(&[andi.id], id))
        .await
        .assert_redirect();
    let mut later = morning();
    later["starts"] = json!("09:00");
    later["ends"] = json!("18:00");
    hr.put(&app, &format!("/attendance/shifts/{id}"), later)
        .await
        .assert_redirect();

    hr.post(
        &app,
        "/attendance/roster-copies",
        json!({ "week": "2026-12-21", "employee_ids": [andi.id] }),
    )
    .await
    .assert_redirect_back_without_errors();

    let next = prop(&app, &hr, "/attendance/roster?week=2026-12-23", "entries").await;
    let labels: Vec<&str> = next.iter().map(|one| one["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Pagi 09:00–18:00"; 5]);
    // The week copied from stays as it was rostered.
    let before = prop(&app, &hr, WEEK, "entries").await;
    assert!(before.iter().all(|one| one["label"] != "Pagi 09:00–18:00"));
}

/// Hours changed since can make two shifts of one day meet; nothing is copied then.
#[laravel::test(app = create)]
async fn copying_a_week_is_refused_when_the_hours_of_now_overlap(app: Application) {
    app.travel_to(at(MONDAY, "06:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let morning_id = shift(&app, &hr, morning()).await;
    let evening = json!({ "code": "SORE", "name": "Sore", "starts": "18:00", "ends": "22:00",
        "break_minutes": 0, "tolerance_minutes": 0 });
    let evening_id = shift(&app, &hr, evening.clone()).await;
    for (shift, split) in [(morning_id, false), (evening_id, true)] {
        let monday = json!({ "employee_ids": [andi.id], "from": MONDAY, "to": MONDAY, "weekdays": [1],
            "shift": shift.to_string(), "split": split });
        hr.post(&app, "/attendance/roster", monday).await.assert_redirect();
    }
    let mut earlier = evening;
    earlier["starts"] = json!("12:00");
    hr.put(&app, &format!("/attendance/shifts/{evening_id}"), earlier)
        .await
        .assert_redirect();

    hr.post(
        &app,
        "/attendance/roster-copies",
        json!({ "week": "2026-12-21", "employee_ids": [andi.id] }),
    )
    .await
    .assert_redirect_back_with_errors(&["shift"]);
    assert!(
        prop(&app, &hr, "/attendance/roster?week=2026-12-23", "entries")
            .await
            .is_empty()
    );
}

#[laravel::test(app = create)]
async fn copying_a_week_leaves_out_shifts_archived_since(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let morning = shift(&app, &hr, morning()).await;
    let evening = shift(
        &app,
        &hr,
        json!({ "code": "SORE", "name": "Sore", "starts": "18:00", "ends": "22:00",
            "break_minutes": 0, "tolerance_minutes": 0 }),
    )
    .await;
    for (shift, split) in [(morning, false), (evening, true)] {
        let monday = json!({ "employee_ids": [andi.id], "from": MONDAY, "to": MONDAY, "weekdays": [1],
            "shift": shift.to_string(), "split": split });
        hr.post(&app, "/attendance/roster", monday).await.assert_redirect();
    }
    hr.delete(&app, &format!("/attendance/shifts/{morning}"))
        .await
        .assert_redirect();

    let copy = json!({ "week": "2026-12-21", "employee_ids": [andi.id] });
    hr.post(&app, "/attendance/roster-copies", copy).await.assert_redirect();

    let next = prop(&app, &hr, "/attendance/roster?week=2026-12-21", "entries").await;
    let labels: Vec<&str> = next.iter().map(|one| one["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Sore 18:00–22:00"]);
}

#[laravel::test(app = create)]
async fn filling_again_after_a_shifts_hours_changed_takes_the_new_ones(app: Application) {
    app.travel_to(at(MONDAY, "06:00"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let id = shift(&app, &hr, morning()).await;
    let fill = |day: &str, weekday: u8, split: bool| {
        json!({ "employee_ids": [andi.id], "from": day, "to": day, "weekdays": [weekday],
            "shift": id.to_string(), "split": split })
    };
    for body in [fill(MONDAY, 1, false), fill("2026-12-15", 2, false)] {
        hr.post(&app, "/attendance/roster", body).await.assert_redirect();
    }
    let mut later = morning();
    later["starts"] = json!("09:00");
    later["ends"] = json!("18:00");
    hr.put(&app, &format!("/attendance/shifts/{id}"), later)
        .await
        .assert_redirect();

    // A split adds other shifts to a day; the same one with old hours is not another.
    for body in [fill(MONDAY, 1, false), fill("2026-12-15", 2, true)] {
        hr.post(&app, "/attendance/roster", body)
            .await
            .assert_redirect_back_without_errors();
    }

    let entries = prop(&app, &hr, WEEK, "entries").await;
    let labels: Vec<&str> = entries.iter().map(|one| one["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Pagi 09:00–18:00", "Pagi 09:00–18:00"]);
}

#[laravel::test(app = create)]
async fn a_day_already_worked_cannot_be_rearranged(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = employee("E-1", "Andi").await;
    let morning = shift(&app, &hr, morning()).await;
    hr.post(&app, "/attendance/roster", weekdays(&[andi.id], morning))
        .await
        .assert_redirect();
    punched(andi.id, MONDAY).await;
    let entry = prop(&app, &hr, WEEK, "entries").await[0]["id"].as_u64().unwrap();

    let off = json!({ "employee_ids": [andi.id], "from": MONDAY, "to": MONDAY, "weekdays": [1], "shift": "off" });
    hr.post(&app, "/attendance/roster", off)
        .await
        .assert_redirect_back_with_errors(&["shift"]);
    hr.delete(&app, &format!("/attendance/roster/{entry}"))
        .await
        .assert_redirect_back_with_errors(&["shift"]);

    assert_eq!(prop(&app, &hr, WEEK, "entries").await.len(), 5);
}
