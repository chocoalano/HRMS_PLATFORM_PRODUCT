//! Records of former employees go only once HR has said how long they are kept.

use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage::{self, FakeDisk};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::{Employee, EmployeeDocument, EmploymentChange};
use crate::domains::employees::{EmployeeStatus, EmploymentType, Movement};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, employee};
use crate::testing::fixtures::{self as common, create, platform};

const HR: [&str; 3] = [
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_UPDATE,
    permission::EMPLOYEES_SENSITIVE,
];

const PDF: &[u8] = b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\n%%EOF\n";

/// Someone with numbers and a paper on file.
async fn on_file(app: &Application, hr: &Person, number: &str, nik: &str) -> u64 {
    let id = employee(number, number, "2015-01-05", None).await;
    hr.put(
        app,
        &format!("/employees/{id}/identity"),
        json!({ "nik": nik, "reason": "Melengkapi data" }),
    )
    .await
    .assert_redirect()
    .assert_session_missing("errors");
    hr.upload(
        app,
        &format!("/employees/{id}/documents"),
        json!({ "kind": "ktp", "expires_on": "" }),
        "file",
        Attachment::from_data(PDF.to_vec(), "ktp.pdf"),
    )
    .await
    .assert_redirect()
    .assert_session_missing("errors");

    id
}

async fn left(id: u64, day: &str) {
    let tenant = common::workforce::tenant().await;
    common::in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(id)) {
            status: EmployeeStatus::Resigned,
        })
        .await
        .unwrap();
        create!(EmploymentChange {
            tenant_id: tenant.id,
            employee_id: id,
            movement: Movement::Resignation,
            employment_type: EmploymentType::Permanent,
            effective_date: day.parse::<Date>().unwrap(),
            reason: "Mengundurkan diri",
            recorded_by_sub: "sub-sari",
            applied_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
    })
    .await;
}

/// Whether the numbers are on file, and where the papers are.
async fn held(id: u64) -> (bool, Vec<String>) {
    common::in_tenant("maju-jaya", async || {
        let key = id as i64;
        let numbers = db::query!("SELECT id FROM employee_identities WHERE employee_id = {key}")
            .select()
            .await
            .unwrap();
        let papers = EmployeeDocument::query()
            .filter(EmployeeDocument::employee_id.eq(id))
            .get()
            .await
            .unwrap();

        (
            !numbers.is_empty(),
            papers.into_iter().map(|paper| paper.path).collect(),
        )
    })
    .await
}

async fn entries(action: &str) -> usize {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

fn files() -> FakeDisk {
    storage::fake("local").unwrap()
}

async fn hr(app: &Application, platform: &FakePlatform) -> Person {
    Person::with(app, platform, "sub-sari", &HR).await
}

#[laravel::test(app = create)]
async fn records_of_former_employees_stay_until_hr_says_how_long(app: Application) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    let disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let long_gone = on_file(&app, &hr, "E-1", "3201010101010001").await;
    let just_gone = on_file(&app, &hr, "E-2", "3201010101010002").await;
    left(long_gone, "2020-06-30").await;
    left(just_gone, "2025-06-30").await;
    let paper = held(long_gone).await.1.remove(0);

    app.command("employees:retention").await.assert_successful();
    assert!(held(long_gone).await.0, "nothing goes while it is off");

    let url = "/employee-reports/retention";
    hr.put(&app, url, json!({ "years": 4 }))
        .await
        .assert_redirect_back_with_errors(&["years"]);
    hr.put(&app, url, json!({ "years": 5 }))
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    app.command("employees:retention").await.assert_successful();
    app.command("employees:retention").await.assert_successful();

    assert_eq!(held(long_gone).await, (false, Vec::new()));
    disk.assert_missing(&paper).await;
    let (numbers, papers) = held(just_gone).await;
    assert!(numbers);
    disk.assert_exists(&papers[0]).await;
    assert_eq!(entries("employees.records_purged").await, 1);
    assert_eq!(entries("employees.retention_changed").await, 1);

    // The person stays on the books: only what identifies them went.
    hr.get(&app, &format!("/employees/{long_gone}")).await.assert_ok();

    hr.put(&app, url, json!({ "years": null }))
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    let page = hr.get(&app, "/employee-reports").await;
    assert_eq!(
        page.assert_ok().assert_inertia().prop("retention").cloned().unwrap()["years"],
        Value::Null
    );
}

#[laravel::test(app = create)]
async fn how_long_ago_someone_left_goes_by_the_companys_day(app: Application) {
    // 03:00 on the 15th in Jakarta, while UTC still says the 14th.
    app.travel_to("2026-12-14T20:00:00Z".parse::<Timestamp>().unwrap());
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let id = on_file(&app, &hr, "E-1", "3201010101010001").await;
    left(id, "2021-12-14").await;
    hr.put(&app, "/employee-reports/retention", json!({ "years": 5 }))
        .await
        .assert_redirect()
        .assert_session_missing("errors");

    app.command("employees:retention").await.assert_successful();

    assert_eq!(held(id).await, (false, Vec::new()));
}

/// Without a structure, a direct edit takes a leaver on again and lets them go again.
#[laravel::test(app = create)]
async fn someone_taken_on_again_is_not_purged_by_their_old_leaving(app: Application) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let id = on_file(&app, &hr, "E-1", "3201010101010001").await;
    left(id, "2020-06-30").await;
    for status in ["active", "resigned"] {
        hr.put(
            &app,
            &format!("/employees/{id}"),
            json!({
                "employee_number": "E-1", "full_name": "E-1", "hire_date": "2015-01-05",
                "email": "e1@example.test", "status": status, "reason": "Perubahan status",
            }),
        )
        .await
        .assert_redirect()
        .assert_session_missing("errors");
        common::in_tenant("maju-jaya", async || {
            let row = Employee::find_or_fail(id).await.unwrap();
            assert_eq!(row.status.has_left(), status == "resigned", "the edit is in");
        })
        .await;
    }
    hr.put(&app, "/employee-reports/retention", json!({ "years": 5 }))
        .await
        .assert_redirect()
        .assert_session_missing("errors");

    app.command("employees:retention").await.assert_successful();

    let (numbers, papers) = held(id).await;
    assert!(numbers && papers.len() == 1, "their last leaving is days old");
}

#[laravel::test(app = create)]
async fn switching_it_on_takes_the_right_to_see_the_numbers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let clerk = Person::with(&app, &platform, "sub-sari", &HR[..2]).await;

    clerk
        .put(&app, "/employee-reports/retention", json!({ "years": 5 }))
        .await
        .assert_forbidden();
}

#[laravel::test(app = create)]
async fn the_purge_is_on_the_schedule(app: Application) {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("employees:retention");
}
