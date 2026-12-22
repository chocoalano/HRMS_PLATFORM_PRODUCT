//! A person asks for their record to change; someone else decides.

use laravel::http::client::Attachment;
use laravel::model::update;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::api::{body, delete, get, put};
use crate::testing::fixtures::workforce::{Person, employee, joins, suspends, told_to, waits_at_most};
use crate::testing::fixtures::{bearers, break_audit, create, in_tenant, platform, token_of};

const HR: [&str; 3] = [
    permission::SELF_VIEW,
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_SENSITIVE,
];
const MINE: [&str; 2] = [permission::SELF_VIEW, permission::SELF_UPDATE];

const PAPER: &[u8] = b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\n%%EOF\n";

/// Sari is HR and has a record of her own. Budi is staff.
struct Office {
    sari: Person,
    budi: Person,
}

async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-budi", "Budi Santoso");
    let sari = Person::with(app, platform, "sub-sari", &[&HR[..], &MINE[1..]].concat()).await;
    let budi = Person::with(app, platform, "sub-budi", &MINE).await;
    employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    employee("E-2", "Sari Lestari", "2020-01-06", Some("sub-sari")).await;

    Office { sari, budi }
}

fn paper() -> Attachment {
    Attachment::from_data(PAPER.to_vec(), "buku-tabungan.pdf")
}

fn account() -> Value {
    json!({ "bank_name": "BCA", "bank_account": "1234567890", "bank_holder": "Budi Santoso" })
}

async fn profile(app: &Application, who: &Person, prop: &str) -> Value {
    who.get(app, "/profile")
        .await
        .assert_ok()
        .assert_inertia()
        .prop(prop)
        .cloned()
        .unwrap_or(Value::Null)
}

async fn waiting(app: &Application, hr: &Person) -> Vec<Value> {
    hr.list(app, "/profile-changes", "pending").await
}

#[laravel::test(app = create)]
async fn a_change_waits_for_someone_else_and_then_reaches_the_record(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;

    office
        .budi
        .post(&app, "/profile/changes", account())
        .await
        .assert_redirect_back_with_errors(&["proof"]);
    office
        .budi
        .upload(&app, "/profile/changes", account(), "proof", paper())
        .await
        .assert_redirect();
    office
        .budi
        .upload(&app, "/profile/changes", account(), "proof", paper())
        .await
        .assert_redirect_back_with_errors(&["change"]);
    assert_eq!(profile(&app, &office.budi, "changes").await[0]["status"], "pending");

    let listed = waiting(&app, &office.sari).await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["employee"], "Budi Santoso");
    assert_eq!(listed[0]["fields"], json!(["bank_name", "bank_account", "bank_holder"]));
    assert!(!listed[0].to_string().contains("1234567890"));
    let id = listed[0]["id"].as_u64().unwrap();
    office.budi.get(&app, "/profile-changes").await.assert_status(403);

    let shown = office.sari.get(&app, &format!("/profile-changes/{id}")).await;
    let page = shown.assert_ok().assert_inertia();
    assert_eq!(page.prop("change").unwrap()["values"][1]["value"], "1234567890");
    office
        .sari
        .get(&app, &format!("/profile-changes/{id}/evidence"))
        .await
        .assert_ok();
    office
        .budi
        .get(&app, &format!("/profile-changes/{id}/evidence"))
        .await
        .assert_status(403);

    let decision = format!("/profile-changes/{id}/decision");
    office
        .budi
        .post(&app, &decision, json!({ "approve": true }))
        .await
        .assert_status(403);
    office
        .sari
        .post(&app, &decision, json!({ "approve": false }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    office
        .sari
        .post(&app, &decision, json!({ "approve": true }))
        .await
        .assert_redirect();

    assert_eq!(
        profile(&app, &office.budi, "identity").await["bank_account"],
        "******7890"
    );
    assert_eq!(profile(&app, &office.budi, "changes").await[0]["status"], "approved");
    assert!(waiting(&app, &office.sari).await.is_empty());
    office
        .sari
        .post(&app, &decision, json!({ "approve": true }))
        .await
        .assert_redirect_back_with_errors(&["change"]);
}

#[laravel::test(app = create)]
async fn a_refused_change_leaves_the_record_and_a_waiting_one_can_be_taken_back(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;

    office
        .budi
        .post(&app, "/profile/changes", json!({ "full_name": "Budi Santoso" }))
        .await
        .assert_redirect_back_with_errors(&["change"]);
    office
        .budi
        .upload(
            &app,
            "/profile/changes",
            json!({ "full_name": "Budi S. Santoso" }),
            "proof",
            paper(),
        )
        .await
        .assert_redirect();
    let id = waiting(&app, &office.sari).await[0]["id"].as_u64().unwrap();
    office
        .sari
        .post(
            &app,
            &format!("/profile-changes/{id}/decision"),
            json!({ "approve": false, "note": "Foto KTP tidak terbaca." }),
        )
        .await
        .assert_redirect();
    assert_eq!(
        profile(&app, &office.budi, "employee").await["full_name"],
        "Budi Santoso"
    );
    assert_eq!(
        profile(&app, &office.budi, "changes").await[0]["note"],
        "Foto KTP tidak terbaca."
    );

    // Gender needs no paper.
    office
        .budi
        .post(&app, "/profile/changes", json!({ "gender": "male" }))
        .await
        .assert_redirect();
    let id = waiting(&app, &office.sari).await[0]["id"].as_u64().unwrap();
    office
        .budi
        .delete(&app, &format!("/profile/changes/{id}"))
        .await
        .assert_redirect();
    assert_eq!(profile(&app, &office.budi, "changes").await[0]["status"], "cancelled");
    assert!(waiting(&app, &office.sari).await.is_empty());
}

#[laravel::test(app = create)]
async fn nobody_decides_their_own_change(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;

    office
        .sari
        .post(&app, "/profile/changes", json!({ "birth_date": "1990-05-17" }))
        .await
        .assert_redirect();
    let id = waiting(&app, &office.sari).await[0]["id"].as_u64().unwrap();
    office
        .sari
        .post(
            &app,
            &format!("/profile-changes/{id}/decision"),
            json!({ "approve": true }),
        )
        .await
        .assert_redirect_back_with_errors(&["change"]);
}

#[laravel::test(app = create)]
async fn the_application_shows_the_profile_and_sends_a_change(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let _office = office(&app, &platform).await;
    drop(web);
    let _api = bearers();

    let profile = |app: &Application| get(app, "sub-budi", "/profile");
    let shown = profile(&app).await;
    shown.assert_ok();
    assert_eq!(body(&shown)["data"]["linked"], true);
    assert_eq!(body(&shown)["data"]["employee"]["full_name"], "Budi Santoso");

    put(
        &app,
        "sub-budi",
        "/profile",
        "contact-1",
        json!({ "phone": "0812", "address": "Jl. Baru 1" }),
    )
    .await
    .assert_ok();
    assert_eq!(body(&profile(&app).await)["data"]["employee"]["phone"], "0812");

    let send = || {
        app.post("/api/v1/hrms/profile-changes")
            .token(token_of("sub-budi"))
            .header("accept", "application/json")
            .header("idempotency-key", "change-one-------")
            .attach("proof", paper())
            .form([("npwp".to_owned(), "123456789012345".to_owned())])
    };
    let first = send().await;
    first.assert_status(201);
    let id = body(&first)["data"]["id"].as_u64().unwrap();
    let again = send().await;
    again.assert_status(201);
    assert_eq!(body(&again)["data"]["id"].as_u64(), Some(id));
    assert_eq!(body(&profile(&app).await)["data"]["changes"][0]["status"], "pending");

    delete(&app, "sub-budi", &format!("/profile-changes/{id}"), "take-back-1")
        .await
        .assert_ok();
    assert_eq!(body(&profile(&app).await)["data"]["changes"][0]["status"], "cancelled");
}

#[laravel::test(app = create)]
async fn a_change_asked_by_an_account_since_stopped_is_closed(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    office
        .budi
        .upload(&app, "/profile/changes", account(), "proof", paper())
        .await
        .assert_redirect();
    let id = waiting(&app, &office.sari).await[0]["id"].as_u64().unwrap();
    suspends(office.budi.sub).await;

    office
        .sari
        .post(
            &app,
            &format!("/profile-changes/{id}/decision"),
            json!({ "approve": true }),
        )
        .await
        .assert_redirect_back_with_errors(&["change"]);
    app.command("profile:close-departed").await.assert_successful();

    assert!(waiting(&app, &office.sari).await.is_empty());
}

fn starting(told: &[(String, bool)], words: &str) -> usize {
    told.iter().filter(|(title, _)| title.starts_with(words)).count()
}

#[laravel::test(app = create)]
async fn a_change_left_too_long_is_brought_up_again_until_it_is_decided(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    waits_at_most("profile_change", 1).await;
    office
        .budi
        .upload(&app, "/profile/changes", account(), "proof", paper())
        .await
        .assert_redirect();
    app.command("employees:chase").await.assert_successful();
    assert_eq!(starting(&told_to("sub-sari").await, "Pengingat:"), 0, "too early");

    app.travel_to("2026-12-14T02:35:00Z".parse::<Timestamp>().unwrap());
    app.command("employees:chase").await.assert_successful();
    app.command("employees:chase").await.assert_successful();
    assert_eq!(starting(&told_to("sub-sari").await, "Pengingat:"), 1);
    assert_eq!(starting(&told_to("sub-sari").await, "Lewat batas waktu:"), 0);

    app.travel_to("2026-12-14T03:10:00Z".parse::<Timestamp>().unwrap());
    app.command("employees:chase").await.assert_successful();
    app.command("employees:chase").await.assert_successful();
    assert_eq!(starting(&told_to("sub-sari").await, "Lewat batas waktu:"), 1);
    assert_eq!(starting(&told_to("sub-budi").await, "Lewat batas waktu:"), 0);

    let id = waiting(&app, &office.sari).await[0]["id"].as_u64().unwrap();
    office
        .sari
        .post(
            &app,
            &format!("/profile-changes/{id}/decision"),
            json!({ "approve": true }),
        )
        .await
        .assert_redirect();
    assert!(told_to("sub-sari").await.iter().all(|(_, dealt)| *dealt));
}

/// A request that could not be written leaves no paper behind.
#[laravel::test(app = create)]
async fn the_paper_of_a_request_that_failed_is_not_left_behind(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;

    break_audit("maju-jaya", true);
    office
        .budi
        .upload(&app, "/profile/changes", account(), "proof", paper())
        .await
        .assert_status(500);
    break_audit("maju-jaya", false);

    let left: Vec<String> = storage::disk("local")
        .unwrap()
        .all_files("tenants")
        .try_collect()
        .await
        .unwrap();
    assert!(left.is_empty(), "{left:?}");
}

/// The one thing someone may ask for before their first day: their own details, bank account
/// included, so that the first pay has somewhere to go. HR still decides.
#[laravel::test(app = create)]
async fn someone_yet_to_start_may_ask_for_their_bank_details_and_hr_decides(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::employee_number.eq("E-1".to_owned())) {
            status: EmployeeStatus::Incoming,
            hire_date: Some("2027-01-04".parse::<Date>().unwrap()),
        })
        .await
        .unwrap();
    })
    .await;

    office
        .budi
        .upload(&app, "/profile/changes", account(), "proof", paper())
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    let listed = waiting(&app, &office.sari).await;
    assert_eq!(listed.len(), 1);
    assert_eq!(profile(&app, &office.budi, "identity").await, Value::Null);
    let id = listed[0]["id"].as_u64().unwrap();
    office
        .sari
        .post(
            &app,
            &format!("/profile-changes/{id}/decision"),
            json!({ "approve": true }),
        )
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    assert_eq!(
        profile(&app, &office.budi, "identity").await["bank_account"],
        "******7890"
    );

    drop(web);
    let _api = bearers();
    let sent = app
        .post("/api/v1/hrms/profile-changes")
        .token(token_of("sub-budi"))
        .header("accept", "application/json")
        .header("idempotency-key", "incoming-change-1")
        .attach("proof", paper())
        .form([("npwp".to_owned(), "123456789012345".to_owned())]);
    sent.await.assert_status(201);
}
