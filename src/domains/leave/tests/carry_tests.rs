//! What the carry-over rules and a change of accrual do to balances already held.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::leave::{Days, EntryKind, LeaveRepository as _, LedgerEntry, Ports as _, ports};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant};
use crate::testing::fixtures::{create, in_tenant, platform, sign_in, tenant_id};

const HR: [&str; 2] = [permission::LEAVE_MANAGE, permission::SELF_VIEW];

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    annual: u64,
    budi_id: u64,
}

fn at(app: &Application, instant: &str) {
    app.travel_to(instant.parse::<Timestamp>().unwrap());
}

/// Signs HR in again: the months that went by ended the session.
async fn back(app: &Application, platform: &FakePlatform, who: &Person) -> Person {
    let cookies = sign_in(app, platform, who.sub).await;
    app.post("/workspace")
        .with_cookies_from(&cookies)
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect();

    Person { cookies, sub: who.sub }
}

/// Budi's annual leave, with `days` granted on `on`.
async fn office(app: &Application, platform: &FakePlatform, on: &str, days: i64) -> Office {
    at(app, on);
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2020-03-02", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    hr.post(app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let annual = hr
        .list(app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Cuti tahunan")
        .and_then(|one| one["id"].as_u64())
        .expect("the type");
    if days > 0 {
        hr.post(
            app,
            "/time-off/grants",
            json!({ "leave_type_id": annual, "employee_ids": [budi_id], "days": days }),
        )
        .await
        .assert_redirect_back_without_errors();
    }

    Office {
        hr,
        budi,
        andi,
        annual,
        budi_id,
    }
}

fn terms(extra: Value) -> Value {
    let mut form = json!({
        "name": "Cuti tahunan", "paid": true, "has_balance": true, "half_day": true,
        "default_days": 12, "min_service_months": 12,
    });
    for (key, value) in extra.as_object().unwrap() {
        form[key] = value.clone();
    }

    form
}

async fn save(app: &Application, hr: &Person, annual: u64, extra: Value) {
    hr.put(app, &format!("/time-off/types/{annual}"), terms(extra))
        .await
        .assert_redirect_back_without_errors();
}

async fn book(office: &Office) -> Vec<LedgerEntry> {
    let budi_id = office.budi_id;

    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);

        ports().leave().ledger(scope, Some(budi_id)).await.unwrap()
    })
    .await
}

fn sum(book: &[LedgerEntry], kind: Option<EntryKind>) -> Days {
    book.iter()
        .filter(|entry| kind.is_none_or(|kind| entry.kind == kind))
        .map(|entry| entry.days)
        .sum()
}

#[laravel::test(app = create)]
async fn tightening_the_carry_over_in_a_year_leaves_that_year_as_it_was(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, "2025-12-15T02:00:00Z", 12).await;
    save(&app, &office.hr, office.annual, json!({ "carry_max": 12 })).await;
    at(&app, "2026-01-02T02:00:00Z");
    app.command("leave:accrue").await.assert_successful();

    at(&app, "2026-06-15T02:00:00Z");
    let hr = back(&app, &platform, &office.hr).await;
    save(
        &app,
        &hr,
        office.annual,
        json!({ "carry_max": 3, "carry_expiry_month": 3 }),
    )
    .await;

    let held = book(&office).await;
    assert_eq!(sum(&held, Some(EntryKind::Expiry)), Days::default());
    assert_eq!(sum(&held, None), Days::whole(12));

    // The new terms hold from the next year on.
    at(&app, "2027-01-02T02:00:00Z");
    app.command("leave:accrue").await.assert_successful();
    assert_eq!(sum(&book(&office).await, None), Days::whole(3));
}

/// Six days brought into 2027 that lapse after June, and twelve new ones.
async fn carried_into_2027(app: &Application, platform: &FakePlatform) -> Office {
    let office = office(app, platform, "2026-12-15T02:00:00Z", 6).await;
    save(
        app,
        &office.hr,
        office.annual,
        json!({ "carry_max": 6, "carry_expiry_month": 6 }),
    )
    .await;
    at(app, "2027-01-04T02:00:00Z");
    app.command("leave:accrue").await.assert_successful();
    let hr = back(app, platform, &office.hr).await;
    hr.post(
        app,
        "/time-off/grants",
        json!({ "leave_type_id": office.annual, "employee_ids": [office.budi_id], "days": 12 }),
    )
    .await
    .assert_redirect_back_without_errors();

    office
}

fn asking(office: &Office, starts_on: &str, ends_on: &str) -> Value {
    json!({
        "leave_type_id": office.annual,
        "starts_on": starts_on,
        "ends_on": ends_on,
        "reason": "Acara keluarga",
    })
}

async fn ask(app: &Application, platform: &FakePlatform, office: &Office, starts_on: &str, ends_on: &str) {
    let budi = back(app, platform, &office.budi).await;
    budi.post(app, "/time-off/requests", asking(office, starts_on, ends_on))
        .await
        .assert_redirect_back_without_errors();
}

async fn answer(app: &Application, platform: &FakePlatform, office: &Office, approved: bool) {
    let andi = back(app, platform, &office.andi).await;
    for waiting in andi.list(app, "/approvals", "waiting").await {
        let decide = waiting["decide_url"].as_str().unwrap().to_owned();
        andi.put(
            app,
            &decide,
            json!({ "approved": approved, "level": 1, "note": "Catatan" }),
        )
        .await
        .assert_redirect_back_without_errors();
    }
}

async fn run_the_calendar(app: &Application, instant: &str) {
    at(app, instant);
    app.command("leave:accrue").await.assert_successful();
}

#[laravel::test(app = create)]
async fn leave_taken_before_the_deadline_uses_carried_days_however_late_it_is_approved(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = carried_into_2027(&app, &platform).await;
    at(&app, "2027-06-18T02:00:00Z");
    ask(&app, &platform, &office, "2027-06-21", "2027-06-25").await;

    // The deadline passes while it waits: nothing is written off yet.
    run_the_calendar(&app, "2027-07-01T02:00:00Z").await;
    assert_eq!(sum(&book(&office).await, Some(EntryKind::Expiry)), Days::default());

    at(&app, "2027-07-02T02:00:00Z");
    answer(&app, &platform, &office, true).await;
    run_the_calendar(&app, "2027-07-03T02:00:00Z").await;

    let held = book(&office).await;
    assert_eq!(sum(&held, Some(EntryKind::Expiry)), Days::whole(-1));
    assert_eq!(sum(&held, None), Days::whole(12));
}

#[laravel::test(app = create)]
async fn carried_days_held_for_a_request_lapse_once_it_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = carried_into_2027(&app, &platform).await;
    at(&app, "2027-06-18T02:00:00Z");
    ask(&app, &platform, &office, "2027-06-21", "2027-06-25").await;
    run_the_calendar(&app, "2027-07-01T02:00:00Z").await;

    answer(&app, &platform, &office, false).await;
    run_the_calendar(&app, "2027-07-02T02:00:00Z").await;

    assert_eq!(sum(&book(&office).await, None), Days::whole(12));
}

#[laravel::test(app = create)]
async fn leave_taken_after_the_deadline_leaves_carried_days_to_lapse(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = carried_into_2027(&app, &platform).await;
    at(&app, "2027-06-18T02:00:00Z");
    ask(&app, &platform, &office, "2027-07-05", "2027-07-09").await;
    answer(&app, &platform, &office, true).await;

    run_the_calendar(&app, "2027-07-01T02:00:00Z").await;

    let held = book(&office).await;
    assert_eq!(sum(&held, Some(EntryKind::Expiry)), Days::whole(-6));
    assert_eq!(sum(&held, None), Days::whole(7));
}

#[laravel::test(app = create)]
async fn days_about_to_lapse_cannot_be_asked_for_after_the_deadline(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = carried_into_2027(&app, &platform).await;
    at(&app, "2027-06-18T02:00:00Z");
    let budi = back(&app, &platform, &office.budi).await;

    // Eighteen days, six of which are gone by July: thirteen July working days are one too many.
    budi.post(&app, "/time-off/requests", asking(&office, "2027-07-05", "2027-07-21"))
        .await
        .assert_redirect_back_with_errors(&["ends_on"]);
    budi.post(&app, "/time-off/requests", asking(&office, "2027-07-05", "2027-07-20"))
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn a_collective_day_counts_on_the_day_it_is_not_on_the_day_it_was_named(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = carried_into_2027(&app, &platform).await;
    at(&app, "2027-06-18T02:00:00Z");
    let hr = back(&app, &platform, &office.hr).await;
    hr.post(
        &app,
        "/time-off/collective-days",
        json!({ "day": "2027-07-05", "name": "Cuti bersama", "leave_type_id": office.annual }),
    )
    .await
    .assert_redirect_back_without_errors();

    run_the_calendar(&app, "2027-07-01T02:00:00Z").await;

    let held = book(&office).await;
    assert_eq!(sum(&held, Some(EntryKind::Expiry)), Days::whole(-6));
    assert_eq!(sum(&held, None), Days::whole(11));
}

#[laravel::test(app = create)]
async fn the_cap_at_new_year_does_not_take_days_already_booked_for_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, "2026-12-15T02:00:00Z", 12).await;
    save(&app, &office.hr, office.annual, json!({ "carry_max": 6 })).await;
    // Seven working days of January, agreed to in December.
    ask(&app, &platform, &office, "2027-01-04", "2027-01-12").await;
    answer(&app, &platform, &office, true).await;

    run_the_calendar(&app, "2027-01-04T02:00:00Z").await;

    let held = book(&office).await;
    assert_eq!(sum(&held, Some(EntryKind::Expiry)), Days::whole(-5));
    assert_eq!(sum(&held, None), Days::default());
}
