//! After the managers, a rule may also ask the department head, HR and Finance, in that order.

use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, told_to, works_in};
use crate::testing::fixtures::{create, platform};

const HR: [&str; 4] = [
    permission::LEAVE_MANAGE,
    permission::SELF_VIEW,
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_UPDATE,
];
const FINANCE: [&str; 2] = [permission::SELF_VIEW, permission::PAYROLL_MANAGE];

/// Budi works in Gudang and reports to Andi.
struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    dewi: Person,
    budi_id: u64,
    andi_id: u64,
    dewi_id: u64,
}

/// Monday 14 December 2026.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    joins(platform, "sub-dewi", "Dewi Anggraini");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let dewi = Person::with(app, platform, "sub-dewi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    let dewi_id = employee("E-3", "Dewi Anggraini", "2019-05-02", Some("sub-dewi")).await;
    reports_to(budi_id, andi_id).await;
    works_in(budi_id, "Gudang").await;
    hr.post(app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();

    Office {
        hr,
        budi,
        andi,
        dewi,
        budi_id,
        andi_id,
        dewi_id,
    }
}

async fn headed_by(app: &Application, hr: &Person, head: u64) {
    hr.post(
        app,
        "/organization/departments",
        json!({ "code": "GDG", "name": "Gudang", "head_employee_id": head }),
    )
    .await
    .assert_redirect_to("/organization");
}

/// One manager turn, then the department head, HR and Finance.
async fn all_turns(app: &Application, hr: &Person) {
    hr.put(
        app,
        "/approval-rules",
        json!({ "subject": "leave", "levels": 1, "department_head": true, "hr": true, "finance": true }),
    )
    .await
    .assert_redirect_back_without_errors();
}

/// Budi asks to be away on the 21st, which needs no balance.
async fn asks(app: &Application, office: &Office) {
    let marriage = office
        .hr
        .list(app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Menikah")
        .and_then(|one| one["id"].as_u64())
        .expect("the type");
    office
        .budi
        .post(
            app,
            "/time-off/requests",
            json!({
                "leave_type_id": marriage,
                "starts_on": "2026-12-21",
                "ends_on": "2026-12-21",
                "reason": "Acara keluarga",
            }),
        )
        .await
        .assert_redirect_back_without_errors();
}

async fn waiting(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/approvals", "waiting").await
}

/// Approves the turn `who` is shown, which must be `level` of `levels`.
async fn approves(app: &Application, who: &Person, level: u64, levels: u64) {
    let one = waiting(app, who).await.remove(0);
    assert_eq!((&one["level"], &one["levels"]), (&json!(level), &json!(levels)));
    let decide = one["decide_url"].as_str().unwrap().to_owned();
    who.put(app, &decide, json!({ "approved": true, "level": level }))
        .await
        .assert_redirect_back_without_errors();
}

async fn mine(app: &Application, budi: &Person) -> Value {
    budi.list(app, "/time-off", "requests").await.remove(0)
}

#[laravel::test(app = create)]
async fn the_department_head_hr_and_finance_answer_after_the_manager(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-fajar", "Fajar Nugroho");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let fajar = Person::with(&app, &platform, "sub-fajar", &FINANCE).await;
    headed_by(&app, &office.hr, office.dewi_id).await;
    all_turns(&app, &office.hr).await;
    asks(&app, &office).await;

    assert!(waiting(&app, &office.dewi).await.is_empty());
    assert!(waiting(&app, &fajar).await.is_empty());
    approves(&app, &office.andi, 1, 4).await;
    assert!(waiting(&app, &fajar).await.is_empty());
    approves(&app, &office.dewi, 2, 4).await;
    assert!(waiting(&app, &fajar).await.is_empty(), "HR comes before Finance");
    assert_eq!(mine(&app, &office.budi).await["progress"]["with_hr"], true);
    approves(&app, &office.hr, 3, 4).await;

    let progress = mine(&app, &office.budi).await["progress"].clone();
    assert_eq!(
        (&progress["with_hr"], &progress["with_finance"]),
        (&json!(false), &json!(true))
    );
    assert!(
        told_to("sub-fajar")
            .await
            .iter()
            .any(|(title, read)| title.starts_with("Menunggu persetujuan Anda") && !read)
    );
    assert!(waiting(&app, &office.dewi).await.is_empty());
    approves(&app, &fajar, 4, 4).await;

    assert_eq!(mine(&app, &office.budi).await["status"], "approved");
    assert!(told_to("sub-fajar").await.iter().all(|(_, read)| *read));
}

#[laravel::test(app = create)]
async fn a_head_who_is_already_asked_or_is_the_one_asking_gets_no_turn_of_their_own(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .hr
        .put(
            &app,
            "/approval-rules",
            json!({ "subject": "leave", "levels": 1, "department_head": true }),
        )
        .await
        .assert_redirect_back_without_errors();

    // No department in the structure yet.
    asks(&app, &office).await;
    assert_eq!(waiting(&app, &office.andi).await[0]["levels"], 1);
    let id = mine(&app, &office.budi).await["id"].as_u64().unwrap();
    office
        .budi
        .delete(&app, &format!("/time-off/requests/{id}"))
        .await
        .assert_redirect_back_without_errors();

    // The head is the manager, who is asked once.
    headed_by(&app, &office.hr, office.andi_id).await;
    asks(&app, &office).await;
    assert_eq!(waiting(&app, &office.andi).await[0]["levels"], 1);
}

#[laravel::test(app = create)]
async fn hr_is_told_when_nobody_keeps_finance(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    headed_by(&app, &office.hr, office.budi_id).await;
    office
        .hr
        .put(
            &app,
            "/approval-rules",
            json!({ "subject": "leave", "levels": 1, "finance": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    asks(&app, &office).await;

    approves(&app, &office.andi, 1, 2).await;

    assert!(
        told_to("sub-sari")
            .await
            .iter()
            .any(|(title, read)| title.starts_with("Menunggu persetujuan Anda") && !read)
    );
    approves(&app, &office.hr, 2, 2).await;
    assert_eq!(mine(&app, &office.budi).await["status"], "approved");
}
