//! Who looked at or took confidential data, how each import went, and where HRMS disagrees with
//! itself, with Finance or with a branch.

use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::Date;
use serde_json::Value;
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::{Employee, ReconciliationIssue};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

const HR: [&str; 5] = [
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_UPDATE,
    permission::EMPLOYEES_IMPORT,
    permission::EMPLOYEES_EXPORT,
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

/// Budi, working in Maju Jaya with exactly these permissions.
async fn hr(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> TestResponse {
    let cookies = sign_in(app, platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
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

async fn employee(number: &str, name: &str, email: &str, status: EmployeeStatus) -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: number,
            full_name: name,
            email: email,
            department: "Keuangan",
            status: status,
        })
        .await
        .unwrap()
    })
    .await
}

async fn prop(app: &Application, cookies: &TestResponse, url: &str, name: &str) -> Value {
    let response = app.get(url).with_cookies_from(cookies).await;
    response.assert_ok();
    let mut seen = Value::Null;
    response.assert_inertia().satisfies(name, |value: Value| {
        seen = value;
        true
    });

    seen
}

fn upload(app: &Application, cookies: &TestResponse, source: &str, file: &str) -> TestRequest {
    app.post("/employee-reconciliations")
        .with_cookies_from(cookies)
        .from("/employee-reconciliations")
        .attach("file", Attachment::from_data(file.as_bytes().to_vec(), "sumber.csv"))
        .form(body(&[("source", source)]))
}

async fn issues() -> Vec<ReconciliationIssue> {
    common::in_tenant("maju-jaya", async || {
        ReconciliationIssue::query()
            .order_by(ReconciliationIssue::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn opening_identity_numbers_and_exporting_are_listed_for_those_trusted_with_them(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr_cookies = hr(&app, &platform, &HR).await;
    let sari = employee("E-001", "Sari Dewi", "sari@maju.test", EmployeeStatus::Active).await;
    app.get(format!("/employees/{}/identity/edit", sari.id))
        .with_cookies_from(&hr_cookies)
        .await
        .assert_ok();
    app.get("/employee-exports?format=csv&purpose=Rekap+audit+internal")
        .with_cookies_from(&hr_cookies)
        .await
        .assert_ok();

    let entries = prop(&app, &hr_cookies, "/employee-access-logs", "entries.data").await;
    let entries = entries.as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["action"], "employee.exported");
    assert_eq!(entries[1]["action"], "employee.identity_viewed");
    assert_eq!(entries[1]["subject"], "E-001");
    assert_eq!(entries[1]["actor"], "Budi Santoso");

    let viewer = hr(&app, &platform, &[permission::EMPLOYEES_VIEW]).await;
    app.get("/employee-access-logs")
        .with_cookies_from(&viewer)
        .await
        .assert_forbidden();
}

#[laravel::test(app = create)]
async fn what_other_modules_did_with_confidential_data_is_listed_too(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr_cookies = hr(&app, &platform, &HR).await;
    let tenant = local_tenant().await;
    let sari = employee("E-001", "Sari Dewi", "sari@maju.test", EmployeeStatus::Active).await;
    let subject = format!("employee:{}", sari.id);
    let actions = [
        "payroll.salary_recorded",
        "payroll.exported",
        "leave.attachment_viewed",
        "attendance.selfie_viewed",
        "attendance.evidence_viewed",
        "ats.candidate_viewed",
        "ats.candidate_cv_downloaded",
        "ats.candidate_consent_evidence_viewed",
        "ats.offer_downloaded",
    ];
    for action in actions {
        common::in_tenant("maju-jaya", async || {
            crate::shared::audit::record(&tenant, None, action, &subject, serde_json::json!({}))
                .await
                .unwrap();
        })
        .await;
    }

    let entries = prop(&app, &hr_cookies, "/employee-access-logs", "entries.data").await;
    assert_eq!(entries[0]["subject"], "E-001");
    let mut listed: Vec<&str> = entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["action"].as_str().unwrap())
        .collect();
    listed.sort_unstable();
    let mut expected = actions.to_vec();
    expected.sort_unstable();
    assert_eq!(listed, expected);
}

#[laravel::test(app = create)]
async fn every_import_is_remembered_with_what_was_wrong(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform, &HR).await;
    let header = "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,status,address";
    let import = |name: &str, rows: &str| {
        app.post("/employee-imports")
            .with_cookies_from(&hr)
            .from("/employee-imports/create")
            .attach(
                "file",
                Attachment::from_data(format!("{header}\n{rows}").into_bytes(), name),
            )
            .form(body(&[]))
    };

    import("salah.csv", "E-001,,x@maju.test,,,,,,,active,\n")
        .await
        .assert_status(422);
    import("benar.csv", "E-001,Andi,x@maju.test,,,,,,,active,\n")
        .await
        .assert_redirect();

    let runs = prop(&app, &hr, "/employee-imports/create", "runs").await;
    let runs = runs.as_array().unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(
        (&runs[0]["file_name"], &runs[0]["outcome"]),
        (&"benar.csv".into(), &"imported".into())
    );
    assert_eq!(runs[0]["created"], 1);
    assert_eq!(runs[1]["outcome"], "rejected");
    assert_eq!(runs[1]["errors"][0]["column"], "full_name");
    assert_eq!(runs[1]["actor"], "Budi Santoso");
}

#[laravel::test(app = create)]
async fn duplicates_unlinked_records_and_expired_papers_are_pointed_out(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform, &HR).await;
    employee("E-001", "Sari Dewi", "sari@maju.test", EmployeeStatus::Active).await;
    employee("E-002", "Sari Lain", "SARI@maju.test", EmployeeStatus::Active).await;
    employee("E-003", "Sudah Pergi", "sari@maju.test", EmployeeStatus::Terminated).await;

    let checks = prop(&app, &hr, "/employee-reconciliations", "checks").await;
    assert_eq!(checks["duplicates"].as_array().unwrap().len(), 1);
    assert_eq!(checks["duplicates"][0]["field"], "email");
    assert_eq!(checks["duplicates"][0]["employees"].as_array().unwrap().len(), 2);
    assert_eq!(checks["unlinked"].as_array().unwrap().len(), 2);
    assert_eq!(checks["stale_documents"].as_array().unwrap().len(), 0);
}

#[laravel::test(app = create)]
async fn a_compared_file_opens_one_item_for_each_difference_with_a_week_to_settle_it(app: Application) {
    app.freeze_time();
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform, &HR).await;
    employee("E-001", "Sari Dewi", "sari@maju.test", EmployeeStatus::Active).await;
    employee("E-002", "Andi Pratama", "andi@maju.test", EmployeeStatus::Active).await;
    let file = "employee_number,full_name,department\nE-001,sari dewi,Pemasaran\nE-009,Orang Baru,Gudang\n";

    upload(&app, &hr, "finance", file)
        .await
        .assert_redirect_to("/employee-reconciliations");

    let found: Vec<(String, String)> = issues()
        .await
        .into_iter()
        .map(|issue| (issue.employee_number, issue.field))
        .collect();
    let expected = [
        ("E-001", "department"),
        ("E-009", "missing_in_hrms"),
        ("E-002", "missing_in_source"),
    ]
    .map(|(number, field)| (number.to_owned(), field.to_owned()));
    assert_eq!(found, expected);
    let first = issues().await.remove(0);
    assert_eq!(
        (first.hrms_value.as_deref(), first.source_value.as_deref()),
        (Some("Keuangan"), Some("Pemasaran"))
    );
    let today: Date = crate::shared::tenancy::today();
    assert_eq!(first.due_on, today.checked_add(7.days()).unwrap());

    // Again with one difference gone: nothing doubles, and what is no longer there is settled.
    let file = "employee_number,full_name,department\nE-001,Sari Dewi,Keuangan\nE-009,Orang Baru,Gudang\n";
    upload(&app, &hr, "finance", file).await.assert_redirect();

    let now = issues().await;
    assert_eq!(now.len(), 3);
    assert_eq!(now.iter().filter(|issue| issue.resolved_at.is_none()).count(), 2);
}

#[laravel::test(app = create)]
async fn an_item_gets_an_owner_and_is_settled_with_a_note(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr_cookies = hr(&app, &platform, &HR).await;
    upload(&app, &hr_cookies, "branch", "employee_number\nE-404\n")
        .await
        .assert_redirect();
    let id = issues().await[0].id;
    let change = |fields: &[(&str, &str)]| {
        app.put(format!("/employee-reconciliations/{id}"))
            .with_cookies_from(&hr_cookies)
            .from("/employee-reconciliations")
            .form(body(fields))
    };

    change(&[("owner", "sub-asing")])
        .await
        .assert_redirect_back_with_errors(&["owner"]);
    change(&[("owner", "sub-budi")]).await.assert_redirect();
    assert_eq!(issues().await[0].owner_sub.as_deref(), Some("sub-budi"));
    change(&[("resolution", "Data cabang sudah diperbaiki")])
        .await
        .assert_redirect();
    let settled = issues().await.remove(0);
    assert!(settled.resolved_at.is_some());
    assert_eq!(settled.resolution.as_deref(), Some("Data cabang sudah diperbaiki"));
    // A settled one is left alone.
    change(&[("owner", "sub-budi")]).await.assert_not_found();

    let audited = common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("reconciliation.issue_resolved"))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await;
    assert_eq!(audited, 1);
}

#[laravel::test(app = create)]
async fn a_file_without_the_number_column_is_refused_and_comparing_needs_permission(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr_cookies = hr(&app, &platform, &HR).await;
    upload(&app, &hr_cookies, "finance", "nama\nSari\n")
        .await
        .assert_redirect_back_with_errors(&["file"]);

    let viewer = hr(&app, &platform, &[permission::EMPLOYEES_VIEW]).await;
    upload(&app, &viewer, "finance", "employee_number\nE-1\n")
        .await
        .assert_forbidden();
    assert!(issues().await.is_empty());
}
