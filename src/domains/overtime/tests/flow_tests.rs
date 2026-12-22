//! Overtime from asking to what is paid.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{
    Person, SELF, employee, joins, punched, reports_to, rostered, set_position, suspends,
};
use crate::testing::fixtures::{create, platform};

const HR: [&str; 3] = [
    permission::OVERTIME_MANAGE,
    permission::EMPLOYEES_UPDATE,
    permission::SELF_VIEW,
];

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    budi_id: u64,
}

/// Monday 14 December 2026. Budi reports to Andi.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;

    Office {
        hr,
        budi,
        andi,
        budi_id,
    }
}

fn asking(work_date: &str, starts: &str, ends: &str) -> Value {
    json!({ "work_date": work_date, "starts": starts, "ends": ends, "reason": "Tutup buku" })
}

async fn mine(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/overtime", "requests").await
}

#[laravel::test(app = create)]
async fn silence_approves_overtime_only_where_hr_chose_so(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .hr
        .put(
            &app,
            "/approval-rules",
            json!({ "subject": "overtime", "levels": 1, "hours": 1, "on_overdue": "approve" }),
        )
        .await
        .assert_redirect_back_without_errors();
    office
        .budi
        .post(&app, "/overtime/requests", asking("2026-12-14", "17:00", "20:00"))
        .await
        .assert_redirect_back_without_errors();

    // Ninety minutes on, within the life of the sessions.
    app.travel_to("2026-12-14T03:30:00Z".parse::<Timestamp>().unwrap());
    app.command("overtime:lapse-approvals").await.assert_successful();

    assert_eq!(mine(&app, &office.budi).await[0]["status"], "approved");
    assert!(office.andi.list(&app, "/approvals", "waiting").await.is_empty());
}

#[laravel::test(app = create)]
async fn approved_overtime_is_worth_its_multiplied_hours(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    // At work from 08:00 to 20:00.
    punched(
        office.budi_id,
        "2026-12-14",
        "2026-12-14T01:00:00Z",
        "2026-12-14T13:00:00Z",
    )
    .await;

    office
        .budi
        .post(&app, "/overtime/requests", asking("2026-12-14", "17:00", "20:00"))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    assert_eq!(waiting[0]["subject"], "overtime");
    assert_eq!(
        waiting[0]["checks"],
        json!([
            { "label": "Jam pada hari itu", "value": "3 jam dari paling banyak 4 jam", "ok": true },
            { "label": "Jam pada minggu itu", "value": "3 jam dari paling banyak 18 jam", "ok": true },
            { "label": "Diajukan", "value": "pada harinya", "ok": true },
        ])
    );
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();

    let line = &mine(&app, &office.budi).await[0];
    assert_eq!(line["status"], "approved");
    assert_eq!(line["paid_minutes"], 180);
    assert_eq!(line["multiplied_hours"], 5.5);
    assert_eq!(line["flag"], Value::Null);

    let id = line["id"].as_u64().unwrap();
    office
        .budi
        .delete(&app, &format!("/overtime/requests/{id}"))
        .await
        .assert_redirect_back_with_errors(&["request"]);
    office
        .hr
        .delete(&app, &format!("/overtime/requests/{id}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(mine(&app, &office.budi).await[0]["status"], "cancelled");
}

#[laravel::test(app = create)]
async fn working_days_are_held_to_the_limits(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let ask = async |body: Value| office.budi.post(&app, "/overtime/requests", body).await;

    ask(asking("2026-12-14", "17:00", "22:00"))
        .await
        .assert_redirect_back_with_errors(&["ends"]);
    for day in ["2026-12-14", "2026-12-15", "2026-12-16", "2026-12-17"] {
        ask(asking(day, "17:00", "21:00"))
            .await
            .assert_redirect_back_without_errors();
    }
    ask(asking("2026-12-14", "19:00", "20:00"))
        .await
        .assert_redirect_back_with_errors(&["starts"]);
    // Sixteen hours are held; two more reach eighteen, a third does not fit.
    ask(asking("2026-12-18", "17:00", "20:00"))
        .await
        .assert_redirect_back_with_errors(&["ends"]);
    ask(asking("2026-12-18", "17:00", "19:00"))
        .await
        .assert_redirect_back_without_errors();
    // The limits do not hold a rest day.
    ask(asking("2026-12-19", "08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();
    ask(asking("2026-12-04", "17:00", "18:00"))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);
}

#[laravel::test(app = create)]
async fn a_level_at_or_above_the_rule_earns_no_overtime(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .hr
        .post(
            &app,
            "/organization/positions",
            json!({ "code": "MGR", "title": "Manajer", "level": 3 }),
        )
        .await
        .assert_redirect();
    set_position(office.budi_id, "Manajer").await;
    let ask = async || {
        office
            .budi
            .post(&app, "/overtime/requests", asking("2026-12-14", "17:00", "18:00"))
            .await
    };
    office
        .hr
        .put(&app, "/overtime/rules", json!({ "exempt_from_level": 3 }))
        .await
        .assert_redirect_back_without_errors();

    ask().await.assert_redirect_back_with_errors(&["work_date"]);
    office
        .budi
        .put(&app, "/overtime/rules", json!({ "exempt_from_level": 9 }))
        .await
        .assert_status(403);
    office
        .hr
        .put(&app, "/overtime/rules", json!({ "exempt_from_level": 4 }))
        .await
        .assert_redirect_back_without_errors();
    ask().await.assert_redirect_back_without_errors();
}

async fn approve_all(app: &Application, who: &Person) {
    for waiting in who.list(app, "/approvals", "waiting").await {
        let decide = waiting["decide_url"].as_str().unwrap().to_owned();
        who.put(app, &decide, json!({ "approved": true, "level": 1 }))
            .await
            .assert_redirect_back_without_errors();
    }
}

#[laravel::test(app = create)]
async fn overtime_nobody_was_seen_at_is_not_paid(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .budi
        .post(&app, "/overtime/requests", asking("2026-12-14", "17:00", "20:00"))
        .await
        .assert_redirect_back_without_errors();
    approve_all(&app, &office.andi).await;

    let line = &mine(&app, &office.budi).await[0];
    assert_eq!(line["paid_minutes"], 0);
    assert_eq!(line["flag"], "no_attendance");
}

#[laravel::test(app = create)]
async fn the_hours_of_a_shift_are_not_overtime(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    rostered(office.budi_id, "2026-12-14", 8 * 60, 17 * 60).await;
    let ask = async |from: &str, to: &str| {
        office
            .budi
            .post(&app, "/overtime/requests", asking("2026-12-14", from, to))
            .await
    };

    ask("08:00", "12:00")
        .await
        .assert_redirect_back_with_errors(&["starts"]);
    ask("16:00", "18:00")
        .await
        .assert_redirect_back_with_errors(&["starts"]);
    ask("06:00", "08:00").await.assert_redirect_back_without_errors();
    ask("17:00", "19:00").await.assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn overtime_after_a_night_shift_is_matched_with_that_night(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    // Sunday 22:00 to Monday 06:00, and at work until Monday 08:00.
    rostered(office.budi_id, "2026-12-13", 22 * 60, 6 * 60).await;
    punched(
        office.budi_id,
        "2026-12-13",
        "2026-12-13T15:00:00Z",
        "2026-12-14T01:00:00Z",
    )
    .await;

    office
        .budi
        .post(&app, "/overtime/requests", asking("2026-12-14", "05:00", "07:00"))
        .await
        .assert_redirect_back_with_errors(&["starts"]);
    office
        .budi
        .post(&app, "/overtime/requests", asking("2026-12-14", "06:00", "08:00"))
        .await
        .assert_redirect_back_without_errors();
    approve_all(&app, &office.andi).await;

    let line = &mine(&app, &office.budi).await[0];
    assert_eq!(line["paid_minutes"], 120);
    assert_eq!(line["flag"], Value::Null);
}

#[laravel::test(app = create)]
async fn today_is_the_day_where_the_person_works(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    office(&app, &platform).await;
    // One in the morning of the fifteenth in Jakarta.
    app.travel_to("2026-12-14T18:00:00Z".parse::<Timestamp>().unwrap());
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;

    budi.post(&app, "/overtime/requests", asking("2026-12-07", "17:00", "18:00"))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);
}

async fn summary(app: &Application, who: &Person) -> Value {
    who.get(app, "/overtime?month=2026-12")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("summary")
        .cloned()
        .unwrap()
}

#[laravel::test(app = create)]
async fn the_summary_adds_hours_and_finds_work_nobody_asked_for(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    // Rostered 08:00 to 17:00, at work until 20:00.
    rostered(office.budi_id, "2026-12-14", 480, 1020).await;
    punched(
        office.budi_id,
        "2026-12-14",
        "2026-12-14T01:00:00Z",
        "2026-12-14T13:00:00Z",
    )
    .await;
    app.travel_to("2026-12-15T02:00:00Z".parse::<Timestamp>().unwrap());
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;

    let before = summary(&app, &hr).await;
    assert_eq!(
        before["unasked"],
        json!([{ "name": "Budi Santoso", "date": "2026-12-14", "minutes": 180 }])
    );
    assert_eq!(before["people"], json!([]));

    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    let andi = Person::with(&app, &platform, "sub-andi", &SELF).await;
    budi.post(&app, "/overtime/requests", asking("2026-12-14", "17:00", "20:00"))
        .await
        .assert_redirect_back_without_errors();
    let decide = andi.list(&app, "/approvals", "waiting").await[0]["decide_url"]
        .as_str()
        .unwrap()
        .to_owned();
    andi.put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();

    let after = summary(&app, &hr).await;
    assert_eq!(after["unasked"], json!([]));
    assert_eq!(
        after["people"],
        json!([{ "name": "Budi Santoso", "department": "Tanpa departemen", "minutes": 180,
            "multiplied_hours": 5.5 }])
    );
    assert_eq!(
        after["departments"],
        json!([{ "department": "Tanpa departemen", "minutes": 180, "multiplied_hours": 5.5 }])
    );
}

#[laravel::test(app = create)]
async fn overtime_still_to_come_of_a_stopped_account_is_closed_and_worked_overtime_stays(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    for day in ["2026-12-14", "2026-12-16"] {
        office
            .budi
            .post(&app, "/overtime/requests", asking(day, "17:00", "19:00"))
            .await
            .assert_redirect_back_without_errors();
    }
    app.travel_to("2026-12-15T02:00:00Z".parse::<Timestamp>().unwrap());
    let andi = Person {
        cookies: crate::testing::fixtures::sign_in(&app, &platform, "sub-andi").await,
        sub: "sub-andi",
    };
    suspends(office.budi.sub).await;

    app.command("overtime:close-departed").await.assert_successful();

    let waiting = andi.list(&app, "/approvals", "waiting").await;
    assert_eq!(waiting.len(), 1);
    assert!(waiting[0]["detail"].as_str().unwrap().starts_with("14/12/2026"));
}

#[laravel::test(app = create)]
async fn the_time_between_two_stretches_at_work_is_not_paid(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    // 08:00 to 18:30, and back from 21:30 to 22:00.
    punched(
        office.budi_id,
        "2026-12-14",
        "2026-12-14T01:00:00Z",
        "2026-12-14T11:30:00Z",
    )
    .await;
    punched(
        office.budi_id,
        "2026-12-14",
        "2026-12-14T14:30:00Z",
        "2026-12-14T15:00:00Z",
    )
    .await;
    office
        .budi
        .post(&app, "/overtime/requests", asking("2026-12-14", "18:00", "22:00"))
        .await
        .assert_redirect_back_without_errors();
    let decide = office.andi.list(&app, "/approvals", "waiting").await[0]["decide_url"]
        .as_str()
        .unwrap()
        .to_owned();
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();

    // Half an hour from 18:00 and half an hour from 21:30.
    assert_eq!(mine(&app, &office.budi).await[0]["paid_minutes"], 60);
}
