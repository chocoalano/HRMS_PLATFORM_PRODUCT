//! Leave from the types to the balance, asked by one person and answered by others.

use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::leave::{Days, EntryKind, LeaveRepository as _, LedgerEntry, Ports as _, ports};
use crate::shared::auth::access::permission;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, leaves, reports_to, rostered};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const HR: [&str; 3] = [
    permission::LEAVE_MANAGE,
    permission::ATTENDANCE_MANAGE,
    permission::SELF_VIEW,
];

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    andi_id: u64,
    budi_id: u64,
}

/// HR, and Budi who reports to Andi. The default types are in place and Budi has twelve days.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    hr.post(app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let office = Office {
        hr,
        budi,
        andi,
        andi_id,
        budi_id,
    };
    let annual = type_id(app, &office.hr, "Cuti tahunan").await;
    office
        .hr
        .post(
            app,
            "/time-off/grants",
            json!({ "leave_type_id": annual, "employee_ids": [budi_id], "days": 12 }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
}

async fn type_id(app: &Application, hr: &Person, name: &str) -> u64 {
    hr.list(app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == name)
        .and_then(|one| one["id"].as_u64())
        .expect("the type")
}

async fn annual_balance(app: &Application, who: &Person) -> Value {
    who.list(app, "/time-off", "balances")
        .await
        .into_iter()
        .find(|one| one["name"] == "Cuti tahunan")
        .expect("a balance")
}

fn asking(leave_type_id: u64, starts_on: &str, ends_on: &str) -> Value {
    json!({
        "leave_type_id": leave_type_id,
        "starts_on": starts_on,
        "ends_on": ends_on,
        "reason": "Acara keluarga",
    })
}

fn half(leave_type_id: u64, portion: &str, starts_on: &str, ends_on: &str) -> Value {
    let mut form = asking(leave_type_id, starts_on, ends_on);
    form["portion"] = json!(portion);

    form
}

async fn waiting(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/approvals", "waiting").await
}

#[laravel::test(app = create)]
async fn days_are_taken_on_approval_and_given_back_when_voided(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .hr
        .post(
            &app,
            "/attendance/holidays",
            json!({ "day": "2026-12-25", "name": "Hari Natal" }),
        )
        .await
        .assert_redirect_back_without_errors();

    // Monday to the next Monday: the holiday and the weekend are not taken.
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-28"))
        .await
        .assert_redirect_back_without_errors();
    let balance = annual_balance(&app, &office.budi).await;
    assert_eq!(
        (&balance["balance"], &balance["pending"], &balance["available"]),
        (&json!(12), &json!(5), &json!(7))
    );
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-28", "2026-12-29"))
        .await
        .assert_redirect_back_with_errors(&["starts_on"]);

    assert!(waiting(&app, &office.budi).await.is_empty());
    let asked = waiting(&app, &office.andi).await;
    assert_eq!(asked[0]["who"], "Budi Santoso");
    let decide = asked[0]["decide_url"].as_str().unwrap().to_owned();
    office
        .andi
        .put(&app, &decide, json!({ "approved": false, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    office
        .budi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();

    let balance = annual_balance(&app, &office.budi).await;
    assert_eq!((&balance["balance"], &balance["pending"]), (&json!(7), &json!(0)));
    let mine = office.budi.list(&app, "/time-off", "requests").await;
    assert_eq!(mine[0]["status"], "approved");
    let id = mine[0]["id"].as_u64().unwrap();
    office
        .budi
        .delete(&app, &format!("/time-off/requests/{id}"))
        .await
        .assert_redirect_back_with_errors(&["request"]);
    office
        .hr
        .delete(&app, &format!("/time-off/requests/{id}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(annual_balance(&app, &office.budi).await["balance"], 12);
}

#[laravel::test(app = create)]
async fn a_second_level_answers_after_the_first_when_the_rule_asks_for_two(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-citra", "Citra Lestari");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let citra = Person::with(&app, &platform, "sub-citra", &SELF).await;
    let citra_id = employee("E-3", "Citra Lestari", "2019-05-02", Some("sub-citra")).await;
    reports_to(office.andi_id, citra_id).await;
    office
        .hr
        .put(&app, "/approval-rules", json!({ "subject": "leave", "levels": 2 }))
        .await
        .assert_redirect_back_without_errors();
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-22"))
        .await
        .assert_redirect_back_without_errors();

    assert!(waiting(&app, &citra).await.is_empty());
    let decide = waiting(&app, &office.andi).await[0]["decide_url"]
        .as_str()
        .unwrap()
        .to_owned();
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(annual_balance(&app, &office.budi).await["pending"], 2);
    assert!(waiting(&app, &office.andi).await.is_empty());
    assert_eq!(waiting(&app, &citra).await.len(), 1);
    // HR may answer any turn, but not the next one with an answer meant for the first.
    office
        .hr
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    citra
        .put(&app, &decide, json!({ "approved": true, "level": 2 }))
        .await
        .assert_redirect_back_without_errors();
    let balance = annual_balance(&app, &office.budi).await;
    assert_eq!((&balance["balance"], &balance["pending"]), (&json!(10), &json!(0)));
}

#[laravel::test(app = create)]
async fn a_request_must_fit_the_type_and_the_balance(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-dewi", "Dewi Anggraini");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let dewi = Person::with(&app, &platform, "sub-dewi", &SELF).await;
    employee("E-4", "Dewi Anggraini", "2026-06-01", Some("sub-dewi")).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    let marriage = type_id(&app, &office.hr, "Menikah").await;
    let ask = async |who: &Person, body: Value| who.post(&app, "/time-off/requests", body).await;

    ask(&dewi, asking(annual, "2026-12-21", "2026-12-21"))
        .await
        .assert_redirect_back_with_errors(&["leave_type_id"]);
    ask(&office.budi, asking(annual, "2027-01-04", "2027-01-22"))
        .await
        .assert_redirect_back_with_errors(&["ends_on"]);
    ask(&office.budi, asking(marriage, "2027-01-04", "2027-01-07"))
        .await
        .assert_redirect_back_with_errors(&["ends_on"]);
    ask(&office.budi, asking(annual, "2026-12-19", "2026-12-20"))
        .await
        .assert_redirect_back_with_errors(&["starts_on"]);
    ask(&office.budi, asking(annual, "2026-12-22", "2026-12-21"))
        .await
        .assert_redirect_back_with_errors(&["ends_on"]);
    assert!(office.budi.list(&app, "/time-off", "requests").await.is_empty());
}

#[laravel::test(app = create)]
async fn a_sick_note_is_required_and_read_only_by_those_concerned(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-eka", "Eka Putra");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let outsider = Person::with(&app, &platform, "sub-eka", &SELF).await;
    employee("E-5", "Eka Putra", "2021-02-01", Some("sub-eka")).await;
    let sick = type_id(&app, &office.hr, "Sakit").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(sick, "2026-12-15", "2026-12-16"))
        .await
        .assert_redirect_back_with_errors(&["attachment"]);
    office
        .budi
        .upload(
            &app,
            "/time-off/requests",
            asking(sick, "2026-12-15", "2026-12-16"),
            "attachment",
            Attachment::from_data(
                b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\n%%EOF\n".to_vec(),
                "surat.pdf",
            ),
        )
        .await
        .assert_redirect_back_without_errors();

    let asked = waiting(&app, &office.andi).await;
    let evidence = asked[0]["evidence_url"].as_str().expect("a link").to_owned();
    office.andi.get(&app, &evidence).await.assert_ok();
    office.budi.get(&app, &evidence).await.assert_ok();
    office.hr.get(&app, &evidence).await.assert_ok();
    outsider.get(&app, &evidence).await.assert_status(404);
}

/// What the bell of this account says.
async fn bell(sub: &str) -> Vec<String> {
    let sub = sub.to_owned();
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub.as_str()))
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.title)
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_delegate_named_after_the_asking_may_answer(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-citra", "Citra Lestari");
    joins(&platform, "sub-lina", "Lina");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let citra = Person::with(&app, &platform, "sub-citra", &SELF).await;
    let citra_id = employee("E-3", "Citra Lestari", "2019-05-02", Some("sub-citra")).await;
    let lina = Person::with(&app, &platform, "sub-lina", &[permission::EMPLOYEES_UPDATE]).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-22"))
        .await
        .assert_redirect_back_without_errors();
    assert!(waiting(&app, &citra).await.is_empty());

    lina.post(
        &app,
        "/organization/delegations",
        json!({
            "manager_id": office.andi_id,
            "delegate_id": citra_id,
            "starts_on": "2026-12-14",
            "ends_on": "2026-12-18",
            "reason": "Dinas luar",
        }),
    )
    .await
    .assert_redirect_back_without_errors();

    let asked = waiting(&app, &citra).await;
    assert_eq!(asked.len(), 1);
    citra
        .put(
            &app,
            asked[0]["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn admins_hear_of_a_request_nobody_can_answer(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-lina", "Lina");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    Person::with(&app, &platform, "sub-lina", &[permission::PERMISSIONS_MANAGE]).await;
    // The only keeper of leave has no manager.
    employee("E-6", "Sari", "2020-01-06", Some("sub-sari")).await;
    let marriage = type_id(&app, &office.hr, "Menikah").await;

    office
        .hr
        .post(&app, "/time-off/requests", asking(marriage, "2026-12-21", "2026-12-22"))
        .await
        .assert_redirect_back_without_errors();

    let told = bell("sub-lina").await;
    assert!(
        told.iter()
            .any(|title| title.starts_with("Belum ada yang bisa memutuskan")),
        "{told:?}"
    );
}

#[laravel::test(app = create)]
async fn keepers_hear_when_the_approver_has_left(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-22"))
        .await
        .assert_redirect_back_without_errors();
    app.command("approvals:remind").await.assert_successful();
    let early = bell("sub-sari").await;
    assert!(early.is_empty(), "{early:?}");

    leaves(office.andi_id).await;
    app.command("approvals:remind").await.assert_successful();
    app.command("approvals:remind").await.assert_successful();

    let told = bell("sub-sari").await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("Budi Santoso"));
}

#[laravel::test(app = create)]
async fn a_balance_cut_while_leave_waits_stops_the_approval(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-23"))
        .await
        .assert_redirect_back_without_errors();
    let asked = waiting(&app, &office.andi).await;
    let budi_id = office.hr.list(&app, "/time-off/admin", "people").await[0]["id"].clone();
    office
        .hr
        .post(
            &app,
            "/time-off/grants",
            json!({ "leave_type_id": annual, "employee_ids": [budi_id], "days": -10, "note": "Koreksi" }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .andi
        .put(
            &app,
            asked[0]["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_with_errors(&["decision"]);

    let balance = annual_balance(&app, &office.budi).await;
    assert_eq!((&balance["balance"], &balance["pending"]), (&json!(2), &json!(3)));
}

#[laravel::test(app = create)]
async fn voiding_gives_back_what_was_taken_even_when_the_type_changed(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    let keeps_balance = |has_balance: bool| {
        json!({
            "name": "Cuti tahunan", "paid": true, "has_balance": has_balance,
            "default_days": 12, "min_service_months": 12,
        })
    };
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-22"))
        .await
        .assert_redirect_back_without_errors();
    let asked = waiting(&app, &office.andi).await;
    office
        .andi
        .put(
            &app,
            asked[0]["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();
    let id = office.budi.list(&app, "/time-off", "requests").await[0]["id"]
        .as_u64()
        .unwrap();

    let type_url = format!("/time-off/types/{annual}");
    office
        .hr
        .put(&app, &type_url, keeps_balance(false))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .delete(&app, &format!("/time-off/requests/{id}"))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .put(&app, &type_url, keeps_balance(true))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(annual_balance(&app, &office.budi).await["balance"], 12);
}

#[laravel::test(app = create)]
async fn leave_is_not_asked_long_after_it_was_taken(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    let ask = async |from: &str| {
        office
            .budi
            .post(&app, "/time-off/requests", asking(annual, from, from))
            .await
    };

    ask("2026-11-13").await.assert_redirect_back_with_errors(&["starts_on"]);
    ask("2026-11-16").await.assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn leave_past_the_end_of_an_employment_is_not_approved(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-22"))
        .await
        .assert_redirect_back_without_errors();
    let asked = waiting(&app, &office.andi).await;
    let budi_id = office.hr.list(&app, "/time-off/admin", "people").await[0]["id"]
        .as_u64()
        .unwrap();
    leaves(budi_id).await;

    office
        .andi
        .put(
            &app,
            asked[0]["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_with_errors(&["decision"]);
}

/// The status of the day on the person's own attendance page.
async fn attendance_on(app: &Application, who: &Person, day: &str) -> String {
    for list in ["today", "history"] {
        let found = who
            .list(app, "/attendance", list)
            .await
            .into_iter()
            .find(|one| one["date"] == day);
        if let Some(one) = found {
            return one["status"].as_str().unwrap().to_owned();
        }
    }
    panic!("nothing on {day}");
}

#[laravel::test(app = create)]
async fn nobody_is_missed_on_a_holiday_or_on_approved_leave(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let budi_id = office.hr.list(&app, "/time-off/admin", "people").await[0]["id"]
        .as_u64()
        .unwrap();
    for day in ["2026-12-16", "2026-12-17", "2026-12-18"] {
        rostered(budi_id, day, 8 * 60, 17 * 60).await;
    }
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-16", "2026-12-16"))
        .await
        .assert_redirect_back_without_errors();
    let asked = waiting(&app, &office.andi).await;
    office
        .andi
        .put(
            &app,
            asked[0]["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(
            &app,
            "/attendance/holidays",
            json!({ "day": "2026-12-17", "name": "Libur bersama" }),
        )
        .await
        .assert_redirect_back_without_errors();

    // Nine in the morning in Jakarta, on the leave, the holiday, and an ordinary day.
    for day in ["2026-12-16", "2026-12-17", "2026-12-18"] {
        app.travel_to(format!("{day}T02:00:00Z").parse::<Timestamp>().unwrap());
        app.command("attendance:alert").await.assert_successful();
    }

    let missed: Vec<String> = bell("sub-budi")
        .await
        .into_iter()
        .filter(|title| title.contains("belum absen"))
        .collect();
    assert_eq!(missed.len(), 1, "only the ordinary day: {missed:?}");

    app.travel_to("2026-12-21T02:00:00Z".parse::<Timestamp>().unwrap());
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    assert_eq!(attendance_on(&app, &budi, "2026-12-16").await, "on_leave");
    assert_eq!(attendance_on(&app, &budi, "2026-12-17").await, "holiday");
    assert_eq!(attendance_on(&app, &budi, "2026-12-18").await, "absent");
}

#[laravel::test(app = create)]
async fn a_type_kept_for_others_is_not_offered(app: Application) {
    let platform = platform();
    joins(&platform, "sub-dewi", "Dewi Anggraini");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let dewi = Person::with(&app, &platform, "sub-dewi", &SELF).await;
    employee("E-4", "Dewi Anggraini", "2026-06-01", Some("sub-dewi")).await;
    office
        .hr
        .post(
            &app,
            "/time-off/types",
            json!({ "name": "Cuti khusus tetap", "paid": true, "employment_types": ["permanent"] }),
        )
        .await
        .assert_redirect_back_without_errors();

    let offered: Vec<Value> = dewi
        .list(&app, "/time-off", "types")
        .await
        .into_iter()
        .map(|one| one["name"].clone())
        .collect();

    assert!(!offered.contains(&json!("Cuti khusus tetap")));
    // Too new for annual leave: still listed, so the refusal can say why.
    assert!(offered.contains(&json!("Cuti tahunan")));
}

#[laravel::test(app = create)]
async fn half_a_day_takes_half_a_day_and_leaves_the_other_half_to_ask(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    let sick = type_id(&app, &office.hr, "Sakit").await;
    let budi = &office.budi;

    budi.post(
        &app,
        "/time-off/requests",
        half(annual, "first_half", "2026-12-21", "2026-12-21"),
    )
    .await
    .assert_redirect_back_without_errors();
    let balance = annual_balance(&app, budi).await;
    assert_eq!(
        (&balance["balance"], &balance["pending"], &balance["available"]),
        (&json!(12), &json!(0.5), &json!(11.5))
    );
    budi.post(
        &app,
        "/time-off/requests",
        half(annual, "second_half", "2026-12-21", "2026-12-21"),
    )
    .await
    .assert_redirect_back_without_errors();
    budi.post(
        &app,
        "/time-off/requests",
        half(annual, "first_half", "2026-12-21", "2026-12-21"),
    )
    .await
    .assert_redirect_back_with_errors(&["starts_on"]);
    budi.post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-21"))
        .await
        .assert_redirect_back_with_errors(&["starts_on"]);
    budi.post(
        &app,
        "/time-off/requests",
        half(annual, "first_half", "2026-12-22", "2026-12-23"),
    )
    .await
    .assert_redirect_back_with_errors(&["ends_on"]);
    // A Saturday, which is not worked.
    budi.post(
        &app,
        "/time-off/requests",
        half(annual, "first_half", "2026-12-26", "2026-12-26"),
    )
    .await
    .assert_redirect_back_with_errors(&["starts_on"]);
    budi.post(
        &app,
        "/time-off/requests",
        half(sick, "first_half", "2026-12-28", "2026-12-28"),
    )
    .await
    .assert_redirect_back_with_errors(&["portion"]);

    for asked in waiting(&app, &office.andi).await {
        office
            .andi
            .put(
                &app,
                asked["decide_url"].as_str().unwrap(),
                json!({ "approved": true, "level": 1 }),
            )
            .await
            .assert_redirect_back_without_errors();
    }
    let balance = annual_balance(&app, budi).await;
    assert_eq!((&balance["balance"], &balance["pending"]), (&json!(11), &json!(0)));
    let mine = budi.list(&app, "/time-off", "requests").await;
    assert_eq!(mine.len(), 2);
    assert!(mine.iter().all(|one| one["days"] == json!(0.5)));

    let budi_id = office.hr.list(&app, "/time-off/admin", "people").await[0]["id"]
        .as_u64()
        .unwrap();
    let take =
        |days: f64| json!({ "leave_type_id": annual, "employee_ids": [budi_id], "days": days, "note": "Koreksi" });
    office
        .hr
        .post(&app, "/time-off/grants", take(-0.5))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(annual_balance(&app, budi).await["balance"], json!(10.5));
    office
        .hr
        .post(&app, "/time-off/grants", take(0.3))
        .await
        .assert_redirect_back_with_errors(&["days"]);
}

#[laravel::test(app = create)]
async fn a_morning_off_is_not_reminded_about_nor_counted_as_the_whole_day(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let budi_id = office.hr.list(&app, "/time-off/admin", "people").await[0]["id"]
        .as_u64()
        .unwrap();
    rostered(budi_id, "2026-12-16", 8 * 60, 17 * 60).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(
            &app,
            "/time-off/requests",
            half(annual, "first_half", "2026-12-16", "2026-12-16"),
        )
        .await
        .assert_redirect_back_without_errors();
    let asked = waiting(&app, &office.andi).await;
    office
        .andi
        .put(
            &app,
            asked[0]["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();
    let missed = async || {
        bell("sub-budi")
            .await
            .into_iter()
            .filter(|title| title.contains("belum absen"))
            .count()
    };

    // Nine in the morning in Jakarta: the morning is off. A quarter past one: the afternoon is overdue.
    app.travel_to("2026-12-16T02:00:00Z".parse::<Timestamp>().unwrap());
    app.command("attendance:alert").await.assert_successful();
    assert_eq!(missed().await, 0);
    app.travel_to("2026-12-16T06:15:00Z".parse::<Timestamp>().unwrap());
    app.command("attendance:alert").await.assert_successful();
    assert_eq!(missed().await, 1);

    app.travel_to("2026-12-21T02:00:00Z".parse::<Timestamp>().unwrap());
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    assert_eq!(attendance_on(&app, &budi, "2026-12-16").await, "absent");
    let history = budi.list(&app, "/attendance", "history").await;
    let day = history.iter().find(|one| one["date"] == "2026-12-16").expect("the day");
    assert_eq!(day["half_leave"], "first_half");
}

/// Saves the annual type again with other terms about how days arrive and leave.
async fn terms(app: &Application, hr: &Person, id: u64, extra: Value) {
    let mut form = json!({
        "name": "Cuti tahunan",
        "paid": true,
        "has_balance": true,
        "half_day": true,
        "default_days": 12,
        "min_service_months": 12,
    });
    form.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    hr.put(app, &format!("/time-off/types/{id}"), form)
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn an_automatic_quota_arrives_once_and_old_days_expire(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    // Signed in afresh each time: months pass between the steps.
    let balance = async || {
        let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
        annual_balance(&app, &budi).await
    };

    // Budi already has twelve days by hand, so the automatic ones start next year.
    terms(
        &app,
        &office.hr,
        annual,
        json!({ "accrual": "yearly", "from_next": true, "carry_max": 6, "carry_expiry_month": 3 }),
    )
    .await;
    app.command("leave:accrue").await.assert_successful();
    assert_eq!(balance().await["balance"], 12);

    app.travel_to("2027-01-01T02:00:00Z".parse::<Timestamp>().unwrap());
    app.command("leave:accrue").await.assert_successful();
    app.command("leave:accrue").await.assert_successful();
    // Six of the old twelve are carried, and the new twelve arrive.
    let now = balance().await;
    assert_eq!(now["balance"], 18);
    assert_eq!(now["expiring"], json!({ "days": 6, "on": "2027-03-31" }));

    app.travel_to("2027-04-01T02:00:00Z".parse::<Timestamp>().unwrap());
    app.command("leave:accrue").await.assert_successful();
    let now = balance().await;
    assert_eq!((&now["balance"], &now["expiring"]), (&json!(12), &Value::Null));
}

#[laravel::test(app = create)]
async fn saving_a_monthly_quota_gives_this_month_at_once(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;

    terms(&app, &office.hr, annual, json!({ "accrual": "monthly" })).await;
    assert_eq!(annual_balance(&app, &office.budi).await["balance"], 13);

    terms(&app, &office.hr, annual, json!({ "accrual": "monthly" })).await;
    app.command("leave:accrue").await.assert_successful();
    assert_eq!(annual_balance(&app, &office.budi).await["balance"], 13);
}

fn collective(day: &str, leave_type_id: u64, working_ids: &[u64]) -> Value {
    json!({
        "day": day,
        "name": "Cuti bersama Natal",
        "leave_type_id": leave_type_id,
        "working_ids": working_ids,
    })
}

#[laravel::test(app = create)]
async fn a_collective_day_off_is_taken_once_and_expects_nobody_but_those_who_keep_working(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    let budi_id = office.hr.list(&app, "/time-off/admin", "people").await[0]["id"]
        .as_u64()
        .unwrap();
    rostered(budi_id, "2026-12-24", 8 * 60, 17 * 60).await;
    rostered(office.andi_id, "2026-12-24", 8 * 60, 17 * 60).await;
    let declare = collective("2026-12-24", annual, &[office.andi_id]);

    office
        .budi
        .post(&app, "/time-off/collective-days", declare.clone())
        .await
        .assert_forbidden();
    office
        .hr
        .post(&app, "/time-off/collective-days", declare.clone())
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(annual_balance(&app, &office.budi).await["balance"], 11);
    let told = office.budi.list(&app, "/time-off", "collective_days").await;
    assert_eq!(
        (&told[0]["day"], &told[0]["working"]),
        (&json!("2026-12-24"), &json!(false))
    );
    office
        .hr
        .post(&app, "/time-off/collective-days", declare)
        .await
        .assert_redirect_back_with_errors(&["day"]);

    // The collective day is not asked for again.
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-23", "2026-12-25"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(annual_balance(&app, &office.budi).await["pending"], 2);
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-24", "2026-12-24"))
        .await
        .assert_redirect_back_with_errors(&["starts_on"]);

    app.travel_to("2026-12-24T02:00:00Z".parse::<Timestamp>().unwrap());
    app.command("attendance:alert").await.assert_successful();
    let reminded = async |sub: &str| {
        bell(sub)
            .await
            .into_iter()
            .filter(|title| title.starts_with("Anda belum absen"))
            .count()
    };
    assert_eq!((reminded("sub-budi").await, reminded("sub-andi").await), (0, 1));
    app.travel_to("2026-12-28T02:00:00Z".parse::<Timestamp>().unwrap());
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    assert_eq!(attendance_on(&app, &budi, "2026-12-24").await, "on_leave");
}

#[laravel::test(app = create)]
async fn a_collective_day_skips_leave_already_taken_and_can_be_withdrawn(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    office
        .budi
        .post(&app, "/time-off/requests", asking(annual, "2026-12-21", "2026-12-22"))
        .await
        .assert_redirect_back_without_errors();
    let asked = waiting(&app, &office.andi).await;
    office
        .andi
        .put(
            &app,
            asked[0]["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .hr
        .post(&app, "/time-off/collective-days", collective("2026-12-22", annual, &[]))
        .await
        .assert_redirect_back_without_errors();
    // Budi already gave that day; Andi, with no days, goes below nothing.
    assert_eq!(annual_balance(&app, &office.budi).await["balance"], 10);
    assert_eq!(annual_balance(&app, &office.andi).await["balance"], -1);

    let id = office.hr.list(&app, "/time-off/admin", "collective_days").await[0]["id"]
        .as_u64()
        .unwrap();
    office
        .hr
        .delete(&app, &format!("/time-off/collective-days/{id}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(annual_balance(&app, &office.budi).await["balance"], 10);
    assert_eq!(annual_balance(&app, &office.andi).await["balance"], 0);
    assert!(
        office
            .hr
            .list(&app, "/time-off/admin", "collective_days")
            .await
            .is_empty()
    );
}

#[laravel::test(app = create)]
async fn the_team_calendar_tells_peers_only_that_someone_is_away(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-citra", "Citra Lestari");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let citra = Person::with(&app, &platform, "sub-citra", &SELF).await;
    let citra_id = employee("E-3", "Citra Lestari", "2019-05-02", Some("sub-citra")).await;
    reports_to(citra_id, office.andi_id).await;
    employee("E-4", "Dewi Anggraini", "2020-01-06", None).await;
    office
        .hr
        .post(
            &app,
            "/attendance/holidays",
            json!({ "day": "2026-12-25", "name": "Hari Natal" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    for day in ["2026-12-21", "2026-12-23"] {
        office
            .budi
            .post(&app, "/time-off/requests", asking(annual, day, day))
            .await
            .assert_redirect_back_without_errors();
    }
    let first = waiting(&app, &office.andi).await[0]["decide_url"]
        .as_str()
        .unwrap()
        .to_owned();
    office
        .andi
        .put(&app, &first, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    let seen = async |who: &Person, name: &str| {
        who.list(&app, "/time-off/calendar?month=2026-12", "members")
            .await
            .into_iter()
            .find(|one| one["name"] == name)
    };

    let peer = seen(&citra, "Budi Santoso").await.expect("a peer");
    assert_eq!(peer["relation"], "peer");
    assert_eq!(
        peer["away"],
        json!([{ "date": "2026-12-21", "label": "Cuti", "portion": null, "pending": false }])
    );
    assert_eq!(
        seen(&citra, "Andi Pratama").await.expect("the manager")["relation"],
        "manager"
    );
    assert!(seen(&citra, "Dewi Anggraini").await.is_none());

    let report = seen(&office.andi, "Budi Santoso").await.expect("a report");
    assert_eq!(report["away"][0]["label"], "Cuti tahunan");
    assert_eq!(
        (&report["away"][1]["date"], &report["away"][1]["pending"]),
        (&json!("2026-12-23"), &json!(true))
    );
    assert!(seen(&office.hr, "Dewi Anggraini").await.is_some());

    let days = citra.list(&app, "/time-off/calendar?month=2026-12", "days").await;
    assert_eq!(days.len(), 31);
    // A Saturday, Christmas, and an ordinary Monday.
    assert_eq!(
        (&days[18]["off"], &days[24]["holiday"], &days[20]["off"]),
        (&json!(true), &json!("Hari Natal"), &json!(false))
    );
}

#[laravel::test(app = create)]
async fn the_leave_report_shows_balances_expiry_use_and_waiting(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    for day in ["2026-12-21", "2026-12-28"] {
        office
            .budi
            .post(&app, "/time-off/requests", asking(annual, day, day))
            .await
            .assert_redirect_back_without_errors();
    }
    let decide = waiting(&app, &office.andi).await[0]["decide_url"]
        .as_str()
        .unwrap()
        .to_owned();
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    expired(office.budi_id, annual, 3).await;
    app.travel_to("2026-12-17T02:00:00Z".parse::<Timestamp>().unwrap());
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;

    let report = hr
        .get(&app, "/time-off/admin")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("report")
        .cloned()
        .unwrap();

    assert_eq!(
        report["balances"],
        json!([{ "name": "Budi Santoso", "type": "Cuti tahunan", "balance": 8, "expired": 3 }])
    );
    assert_eq!(
        report["used"],
        json!([{ "type": "Cuti tahunan", "days": 1, "requests": 1 }])
    );
    assert_eq!(
        report["waiting"],
        json!([{ "name": "Budi Santoso", "type": "Cuti tahunan", "starts_on": "2026-12-28", "waited_days": 3 }])
    );
}

/// Days of the balance that did not survive the year.
async fn expired(employee: u64, leave_type: u64, days: u16) {
    in_tenant("maju-jaya", async || {
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
            .await
            .unwrap()
            .unwrap();
        let entry = LedgerEntry {
            employee_id: employee,
            leave_type_id: leave_type,
            kind: EntryKind::Expiry,
            days: Days::of(-f64::from(days)).unwrap(),
            effective_on: "2026-12-01".parse().unwrap(),
            period: None,
            request_id: None,
            note: None,
            recorded_by_sub: "system".to_owned(),
        };
        ports().leave().record(TenantScope::of(&tenant), &entry).await.unwrap();
    })
    .await;
}

/// A collective day over leave that waits takes nothing; once that leave is not taken after all, the
/// day is still everyone's day off.
#[laravel::test(app = create)]
async fn a_collective_day_is_taken_once_the_leave_that_covered_it_falls_away(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let annual = type_id(&app, &office.hr, "Cuti tahunan").await;
    let declare = async |day: &str| {
        office
            .hr
            .post(
                &app,
                "/time-off/collective-days",
                json!({ "day": day, "name": "Cuti bersama", "leave_type_id": annual }),
            )
            .await
            .assert_redirect_back_without_errors();
    };
    let ask = async |from: &str, to: &str| {
        office
            .budi
            .post(&app, "/time-off/requests", asking(annual, from, to))
            .await
            .assert_redirect_back_without_errors();
    };
    let decide = async |approved: bool| {
        let waiting = waiting(&app, &office.andi).await;
        let url = waiting[0]["decide_url"].as_str().unwrap().to_owned();
        office
            .andi
            .put(
                &app,
                &url,
                json!({ "approved": approved, "level": 1, "note": "Catatan" }),
            )
            .await
            .assert_redirect_back_without_errors();
    };
    let newest = async || {
        office.budi.list(&app, "/time-off", "requests").await[0]["id"]
            .as_u64()
            .unwrap()
    };
    let balance = async || annual_balance(&app, &office.budi).await["balance"].clone();

    // Refused.
    ask("2026-12-21", "2026-12-21").await;
    declare("2026-12-21").await;
    assert_eq!(balance().await, json!(12));
    decide(false).await;
    assert_eq!(balance().await, json!(11));

    // Taken back while it waits.
    ask("2026-12-22", "2026-12-22").await;
    declare("2026-12-22").await;
    let id = newest().await;
    office
        .budi
        .delete(&app, &format!("/time-off/requests/{id}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(balance().await, json!(10));

    // Voided after approval: two days come back, and the collective one is taken.
    ask("2026-12-28", "2026-12-29").await;
    decide(true).await;
    declare("2026-12-28").await;
    assert_eq!(balance().await, json!(8));
    let id = newest().await;
    office
        .hr
        .delete(&app, &format!("/time-off/requests/{id}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(balance().await, json!(9));
}
