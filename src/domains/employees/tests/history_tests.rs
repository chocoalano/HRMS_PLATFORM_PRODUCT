//! Every change to a master record keeps who made it, the day it holds from, why, and what it was
//! before.

use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::Date;
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use super::common::Approver;
use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::{Employee, EmploymentChange};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};
use laravel::model::create;

const HR: [&str; 5] = [
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_CREATE,
    permission::EMPLOYEES_UPDATE,
    permission::EMPLOYEES_DELETE,
    permission::EMPLOYEES_SENSITIVE,
];

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

/// Budi, working in Maju Jaya with every permission on employees.
async fn hr(app: &Application, platform: &FakePlatform) -> TestResponse {
    let cookies = sign_in(app, platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions: Vec<String> = HR.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    cookies
}

fn body(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once(("tenant", tenant_id("maju-jaya")))
        .chain(fields.iter().copied())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

/// The fields of a valid form for Sari, with `changes` over them.
fn sari(changes: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut fields = vec![
        ("employee_number", "E-001"),
        ("full_name", "Sari Dewi"),
        ("email", "sari@maju.test"),
        ("position", "Staf"),
        ("status", "active"),
    ];
    for (key, value) in changes {
        fields.retain(|(name, _)| name != key);
        fields.push((key, value));
    }

    body(&fields)
}

fn create_sari(app: &Application, cookies: &TestResponse, changes: &[(&str, &str)]) -> TestRequest {
    app.post("/employees")
        .with_cookies_from(cookies)
        .from("/employees/create")
        .form(sari(changes))
}

fn edit(app: &Application, cookies: &TestResponse, id: u64, changes: &[(&str, &str)]) -> TestRequest {
    app.put(format!("/employees/{id}"))
        .with_cookies_from(cookies)
        .from(&format!("/employees/{id}/edit"))
        .form(sari(changes))
}

async fn stored(number: &str) -> Employee {
    common::in_tenant("maju-jaya", async || {
        Employee::query()
            .filter(Employee::employee_number.eq(number))
            .order_by(Employee::id.desc())
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await
}

/// The `history` the employee's page shows, the latest first.
async fn history(app: &Application, cookies: &TestResponse, id: u64) -> Vec<Value> {
    let response = app.get(format!("/employees/{id}")).with_cookies_from(cookies).await;
    response.assert_ok();
    let mut kept = Vec::new();
    response.assert_inertia().satisfies("history", |rows: Vec<Value>| {
        kept = rows;
        true
    });

    kept
}

fn day(from_today: i64) -> String {
    let today: Date = crate::shared::tenancy::today();

    today.checked_add(from_today.days()).unwrap().to_string()
}

#[laravel::test(app = create)]
async fn a_new_record_starts_its_history_and_its_employment(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let (joined, end) = (day(-10), day(355));

    create_sari(
        &app,
        &hr,
        &[
            ("hire_date", &joined),
            ("employment_type", "contract"),
            ("contract_end", &end),
        ],
    )
    .await
    .assert_redirect();

    let id = stored("E-001").await.id;
    let kept = history(&app, &hr, id).await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["reason"], "Data awal karyawan");
    assert_eq!(kept[0]["effective_date"], joined.as_str());
    assert_eq!(kept[0]["source"], "form");
    app.get(format!("/employees/{id}"))
        .with_cookies_from(&hr)
        .await
        .assert_inertia()
        .equals("employment.current.employment_type", "contract")
        .equals("employment.current.contract_end", end.as_str())
        .equals("employment.current.effective_date", joined.as_str());
}

#[laravel::test(app = create)]
async fn a_new_contract_without_an_end_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;

    create_sari(&app, &hr, &[("employment_type", "contract")])
        .await
        .assert_redirect_back_with_errors(&["contract_end"]);
    create_sari(&app, &hr, &[("contract_end", &day(90))])
        .await
        .assert_redirect_back_with_errors(&["employment_type"]);
}

#[laravel::test(app = create)]
async fn a_change_needs_a_reason_and_keeps_what_was_there_before(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    create_sari(&app, &hr, &[]).await.assert_redirect();
    let id = stored("E-001").await.id;

    edit(&app, &hr, id, &[("position", "Supervisor")])
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    assert_eq!(stored("E-001").await.position.as_deref(), Some("Staf"));

    let since = day(-3);
    edit(
        &app,
        &hr,
        id,
        &[
            ("position", "Supervisor"),
            ("reason", "Promosi"),
            ("effective_date", &since),
        ],
    )
    .await
    .assert_redirect_to(format!("/employees/{id}"));

    let kept = history(&app, &hr, id).await;
    assert_eq!(kept.len(), 2);
    let latest = &kept[0];
    assert_eq!(latest["reason"], "Promosi");
    assert_eq!(latest["effective_date"], since.as_str());
    assert_eq!(latest["actor"], "Budi Santoso");
    assert_eq!(
        latest["changes"],
        serde_json::json!([{ "field": "position", "before": "Staf", "after": "Supervisor" }])
    );
}

#[laravel::test(app = create)]
async fn a_change_is_not_dated_in_the_future_and_nothing_changed_adds_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    create_sari(&app, &hr, &[]).await.assert_redirect();
    let id = stored("E-001").await.id;

    edit(
        &app,
        &hr,
        id,
        &[
            ("position", "Manajer"),
            ("reason", "Promosi"),
            ("effective_date", &day(5)),
        ],
    )
    .await
    .assert_redirect_back_with_errors(&["effective_date"]);

    edit(&app, &hr, id, &[("reason", "Tanpa perubahan")])
        .await
        .assert_redirect();
    assert_eq!(history(&app, &hr, id).await.len(), 1);
}

#[laravel::test(app = create)]
async fn identity_changes_name_the_fields_and_keep_no_values(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    create_sari(&app, &hr, &[]).await.assert_redirect();
    let id = stored("E-001").await.id;
    let save = |fields: &[(&str, &str)]| {
        app.put(format!("/employees/{id}/identity"))
            .with_cookies_from(&hr)
            .from(&format!("/employees/{id}/identity/edit"))
            .form(body(fields))
    };

    save(&[("nik", "3201123456780004")])
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    save(&[("nik", "3201123456780004"), ("reason", "Melengkapi data")])
        .await
        .assert_redirect_to(format!("/employees/{id}"));

    let latest = history(&app, &hr, id).await.remove(0);
    assert_eq!(latest["reason"], "Melengkapi data");
    assert_eq!(
        latest["changes"],
        serde_json::json!([{ "field": "nik", "before": null, "after": null }])
    );
}

#[laravel::test(app = create)]
async fn deleting_needs_a_reason(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    create_sari(&app, &hr, &[]).await.assert_redirect();
    let id = stored("E-001").await.id;
    let remove = |fields: &[(&str, &str)]| {
        app.delete(format!("/employees/{id}"))
            .with_cookies_from(&hr)
            .from(&format!("/employees/{id}"))
            .form(body(fields))
    };

    remove(&[]).await.assert_redirect_back_with_errors(&["reason"]);
    assert_eq!(stored("E-001").await.deleted_at, None);
    remove(&[("reason", "Data ganda")])
        .await
        .assert_redirect_to("/employees");
    assert!(stored("E-001").await.deleted_at.is_some());
}

#[laravel::test(app = create)]
async fn someone_who_resigned_has_left(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    create_sari(&app, &hr, &[]).await.assert_redirect();
    let id = stored("E-001").await.id;

    edit(
        &app,
        &hr,
        id,
        &[("status", "resigned"), ("reason", "Surat pengunduran diri")],
    )
    .await
    .assert_redirect_to(format!("/employees/{id}"));
    assert_eq!(stored("E-001").await.status, EmployeeStatus::Resigned);
    let events = common::in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(events.last().unwrap().name, "hrms.employee.terminated.v1");

    // Their email is free for someone else.
    create_sari(&app, &hr, &[("employee_number", "E-002")])
        .await
        .assert_redirect();
}

#[laravel::test(app = create)]
async fn a_change_recorded_for_later_keeps_its_own_day_and_reason(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    create_sari(&app, &hr, &[]).await.assert_redirect();
    let id = stored("E-001").await.id;
    let later = day(2);

    app.post(format!("/employees/{id}/employment-changes"))
        .with_cookies_from(&hr)
        .from(&format!("/employees/{id}"))
        .form(body(&[
            ("movement", "promotion"),
            ("employment_type", "permanent"),
            ("position", "Manajer"),
            ("effective_date", &later),
            ("reason", "Promosi tahunan"),
            ("affects_salary", "1"),
        ]))
        .await
        .assert_redirect();
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;
    app.travel(3.days());
    app.command("employment:apply").await.assert_successful();
    // Three days later the earlier session is over.
    let again = sign_in(&app, &platform, "sub-budi").await;

    let kept = history(&app, &again, id).await;
    assert_eq!(kept[0]["reason"], "Promosi tahunan");
    assert_eq!(kept[0]["effective_date"], later.as_str());
    assert_eq!(kept[0]["source"], "system");
    let change = common::in_tenant("maju-jaya", async || {
        EmploymentChange::query().get().await.unwrap().remove(0)
    })
    .await;
    assert!(change.affects_salary);
}

#[laravel::test(app = create)]
async fn a_legal_document_of_another_employee_cannot_be_named(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    create_sari(&app, &hr, &[]).await.assert_redirect();
    let id = stored("E-001").await.id;

    app.post(format!("/employees/{id}/employment-changes"))
        .with_cookies_from(&hr)
        .from(&format!("/employees/{id}"))
        .form(body(&[
            ("movement", "permanent"),
            ("employment_type", "permanent"),
            ("effective_date", &day(0)),
            ("reason", "Pengangkatan"),
            ("document_id", "999"),
        ]))
        .await
        .assert_redirect_back_with_errors(&["document_id"]);
}

async fn importer(cookies: &TestResponse) -> &TestResponse {
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions = [
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_IMPORT,
            permission::EMPLOYEES_EXPORT,
        ];
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    cookies
}

fn upload(app: &Application, cookies: &TestResponse, file: &str) -> TestRequest {
    app.post("/employee-imports")
        .with_cookies_from(cookies)
        .from("/employee-imports/create")
        .attach("file", Attachment::from_data(file.as_bytes().to_vec(), "karyawan.csv"))
        .form([("tenant", tenant_id("maju-jaya"))])
}

const WITH_EMPLOYMENT: &str = "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,\
                               status,address,employment_type,contract_end";

async fn kept_changes() -> Vec<EmploymentChange> {
    common::in_tenant("maju-jaya", async || {
        EmploymentChange::query()
            .order_by(EmploymentChange::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn an_import_records_how_people_are_employed_and_an_export_says_so(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let hr = importer(&hr).await;
    let end = day(200);
    let row = |kind: &str, end: &str| {
        format!("{WITH_EMPLOYMENT}\nE-001,Sari Dewi,sari@maju.test,,,,,,2026-01-05,active,,{kind},{end}\n")
    };

    upload(&app, hr, &row("PKWT", &end))
        .await
        .assert_redirect_to("/employees");
    // The same file again changes nothing.
    upload(&app, hr, &row("PKWT", &end))
        .await
        .assert_redirect_to("/employees");

    let kept = kept_changes().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].contract_end.map(|date| date.to_string()), Some(end.clone()));
    assert_eq!(kept[0].effective_date.to_string(), "2026-01-05");

    // Becoming permanent is a new change, from today.
    upload(&app, hr, &row("permanent", ""))
        .await
        .assert_redirect_to("/employees");
    let kept = kept_changes().await;
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1].effective_date.to_string(), day(0));
    assert_eq!(kept[1].reason, "Impor file");
    // It changes an agreement already kept, so a second person approves it first.
    Approver::sign_in(&app, &platform).await.approve_all(&app).await;

    let file = app
        .get("/employee-exports?format=csv&purpose=Rekap+audit+internal")
        .with_cookies_from(hr)
        .await
        .assert_ok()
        .text();
    let mut lines = file.trim_start_matches('\u{FEFF}').lines();
    assert!(lines.next().unwrap().ends_with("address,employment_type,contract_end"));
    assert!(lines.next().unwrap().ends_with(",permanent,"));
}

#[laravel::test(app = create)]
async fn an_import_refuses_an_employment_that_does_not_add_up(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let hr = importer(&hr).await;
    let file = format!(
        "{WITH_EMPLOYMENT}\n\
         E-001,Sari,sari@maju.test,,,,,,,active,,contract,\n\
         E-002,Andi,andi@maju.test,,,,,,,active,,tetap,\n\
         E-003,Rina,rina@maju.test,,,,,,,active,,,2027-01-01\n"
    );

    upload(&app, hr, &file)
        .await
        .assert_status(422)
        .assert_inertia()
        .equals("total_errors", 3)
        .equals("row_errors.0.column", "contract_end")
        .equals("row_errors.1.column", "employment_type")
        .equals("row_errors.2.column", "employment_type");
}
