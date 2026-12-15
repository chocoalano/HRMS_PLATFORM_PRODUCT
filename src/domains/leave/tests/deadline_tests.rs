//! A turn that is left too long: reminded, handed to HR, or approved when HR chose so.

use laravel::model::update;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::leave::{Days, EntryKind, LeaveRepository as _, LedgerEntry, Ports as _, ports};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to};
use crate::testing::fixtures::{create, in_tenant, platform, sign_in, tenant_id};

const HR: [&str; 3] = [
    permission::LEAVE_MANAGE,
    permission::ATTENDANCE_MANAGE,
    permission::SELF_VIEW,
];

/// Monday, 09:00 in Jakarta.
const ASKED: &str = "2026-12-14T02:00:00Z";

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    annual: u64,
    budi_id: u64,
}

/// HR, and Budi who reports to Andi and has twelve days of annual leave.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    at(app, ASKED);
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
    let annual = hr
        .list(app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Cuti tahunan")
        .and_then(|one| one["id"].as_u64())
        .expect("the type");
    hr.post(
        app,
        "/time-off/grants",
        json!({ "leave_type_id": annual, "employee_ids": [budi_id], "days": 12 }),
    )
    .await
    .assert_redirect_back_without_errors();

    Office {
        hr,
        budi,
        andi,
        annual,
        budi_id,
    }
}

fn at(app: &Application, instant: &str) {
    app.travel_to(instant.parse::<Timestamp>().unwrap());
}

/// Signs the person in again: the hours that went by ended their session.
async fn back(app: &Application, platform: &FakePlatform, who: &Person) -> Person {
    let cookies = sign_in(app, platform, who.sub).await;
    if who.sub == "sub-sari" {
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id("maju-jaya"))])
            .await
            .assert_redirect();
    }

    Person { cookies, sub: who.sub }
}

async fn rule(app: &Application, hr: &Person, hours: u16, on_overdue: &str) {
    hr.put(
        app,
        "/approval-rules",
        json!({ "subject": "leave", "levels": 1, "hours": hours, "on_overdue": on_overdue }),
    )
    .await
    .assert_redirect_back_without_errors();
}

async fn ask(app: &Application, office: &Office) {
    office
        .budi
        .post(
            app,
            "/time-off/requests",
            json!({
                "leave_type_id": office.annual,
                "starts_on": "2026-12-21",
                "ends_on": "2026-12-22",
                "reason": "Acara keluarga",
            }),
        )
        .await
        .assert_redirect_back_without_errors();
}

async fn waiting(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/approvals", "waiting").await
}

async fn requests(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/time-off", "requests").await
}

/// What the person was told that is about this request's turn.
async fn told(sub: &str) -> Vec<String> {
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

fn starting(titles: &[String], words: &str) -> usize {
    titles.iter().filter(|title| title.starts_with(words)).count()
}

#[laravel::test(app = create)]
async fn a_turn_left_too_long_is_reminded_then_handed_to_hr(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    rule(&app, &office.hr, 24, "escalate").await;
    ask(&app, &office).await;

    let turn = waiting(&app, &office.andi).await.remove(0);
    assert_eq!(turn["due_at"], "2026-12-15T02:00:00Z");
    assert_eq!(turn["overdue"], false);
    app.command("approvals:deadlines").await.assert_successful();
    assert_eq!(starting(&told("sub-andi").await, "Pengingat:"), 0, "too early");

    // Past half of the time.
    at(&app, "2026-12-14T15:00:00Z");
    app.command("approvals:deadlines").await.assert_successful();
    app.command("approvals:deadlines").await.assert_successful();
    assert_eq!(starting(&told("sub-andi").await, "Pengingat:"), 1);
    assert_eq!(starting(&told("sub-sari").await, "Lewat batas waktu:"), 0);

    at(&app, "2026-12-15T03:00:00Z");
    app.command("approvals:deadlines").await.assert_successful();
    app.command("approvals:deadlines").await.assert_successful();
    assert_eq!(starting(&told("sub-sari").await, "Lewat batas waktu:"), 1);
    let hr = back(&app, &platform, &office.hr).await;
    assert_eq!(waiting(&app, &hr).await[0]["overdue"], true);
    // Silence approves nothing unless HR said so.
    app.command("leave:lapse-approvals").await.assert_successful();
    let budi = back(&app, &platform, &office.budi).await;
    assert_eq!(requests(&app, &budi).await[0]["status"], "pending");
}

#[laravel::test(app = create)]
async fn hr_may_choose_that_silence_approves(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    rule(&app, &office.hr, 24, "approve").await;
    ask(&app, &office).await;

    at(&app, "2026-12-15T01:00:00Z");
    app.command("leave:lapse-approvals").await.assert_successful();
    let budi = back(&app, &platform, &office.budi).await;
    assert_eq!(requests(&app, &budi).await[0]["status"], "pending", "not due yet");

    at(&app, "2026-12-15T03:00:00Z");
    app.command("leave:lapse-approvals").await.assert_successful();
    app.command("leave:lapse-approvals").await.assert_successful();

    let budi = back(&app, &platform, &office.budi).await;
    let mine = requests(&app, &budi).await.remove(0);
    assert_eq!(mine["status"], "approved");
    assert_eq!(
        mine["progress"]["note"],
        "Disetujui otomatis karena melewati batas waktu."
    );
    let balance = budi
        .list(&app, "/time-off", "balances")
        .await
        .into_iter()
        .find(|one| one["name"] == "Cuti tahunan")
        .unwrap();
    assert_eq!((&balance["balance"], &balance["pending"]), (&json!(10), &json!(0)));
    let andi = back(&app, &platform, &office.andi).await;
    assert!(waiting(&app, &andi).await.is_empty());
    assert_eq!(
        told("sub-budi")
            .await
            .iter()
            .filter(|title| title.ends_with("disetujui."))
            .count(),
        1
    );
}

#[laravel::test(app = create)]
async fn a_change_of_rule_leaves_what_already_waits(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    rule(&app, &office.hr, 24, "escalate").await;
    ask(&app, &office).await;
    let version = office.hr.list(&app, "/approvals", "rules").await[0]["version"].as_u64();
    assert_eq!(version, Some(1));

    rule(&app, &office.hr, 1, "approve").await;

    assert_eq!(office.hr.list(&app, "/approvals", "rules").await[0]["version"], 2);
    at(&app, "2026-12-14T05:00:00Z");
    app.command("leave:lapse-approvals").await.assert_successful();
    let budi = back(&app, &platform, &office.budi).await;
    assert_eq!(requests(&app, &budi).await[0]["status"], "pending");
    let andi = back(&app, &platform, &office.andi).await;
    assert_eq!(waiting(&app, &andi).await[0]["due_at"], "2026-12-15T02:00:00Z");
}

#[laravel::test(app = create)]
async fn an_approver_who_cannot_sign_in_leaves_the_turn_to_hr(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    update!(User::query().filter(User::sub.eq("sub-andi")) { suspended: true })
        .await
        .unwrap();

    ask(&app, &office).await;

    assert_eq!(requests(&app, &office.budi).await[0]["progress"]["with_hr"], true);
    assert_eq!(waiting(&app, &office.hr).await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_deadline_is_a_sensible_number_of_hours(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    for (hours, on_overdue, field) in [
        (0, "escalate", "hours"),
        (721, "escalate", "hours"),
        (24, "forget", "on_overdue"),
    ] {
        office
            .hr
            .put(
                &app,
                "/approval-rules",
                json!({ "subject": "leave", "levels": 1, "hours": hours, "on_overdue": on_overdue }),
            )
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
}

#[laravel::test(app = create)]
async fn what_can_no_longer_be_approved_goes_to_hr_instead(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    rule(&app, &office.hr, 24, "approve").await;
    ask(&app, &office).await;
    // The balance ran out while it waited.
    spend(office.budi_id, office.annual, 12).await;

    at(&app, "2026-12-15T03:00:00Z");
    app.command("leave:lapse-approvals").await.assert_successful();
    app.command("leave:lapse-approvals").await.assert_successful();

    assert_eq!(starting(&told("sub-sari").await, "Lewat batas waktu:"), 1);
    let budi = back(&app, &platform, &office.budi).await;
    assert_eq!(requests(&app, &budi).await[0]["status"], "pending");
}

/// Takes days out of the balance, as an expiry would.
async fn spend(employee: u64, leave_type: u64, days: u16) {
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
