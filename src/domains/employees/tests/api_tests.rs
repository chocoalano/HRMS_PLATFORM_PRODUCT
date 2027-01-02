//! The employee API for other systems: what a token may read and change, in the tenant the platform
//! says it belongs to, with one shape for refusals and no write done twice.

use laravel::http::client::Attachment;
use laravel::http::client::{self, HttpFake, Request};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::records::{Employee, EmploymentChange, ImportRun};
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{audit_trails, create, in_tenant, renamed, sso_tenant, tenant_id};

const EMPLOYEES: &str = "/api/v1/hrms/employees";
const TOKEN: &str = "an-access-token";
const SUB: &str = "sub-api";

/// The platform, answering userinfo for `TOKEN` alone and inviting whoever it is asked to.
fn platform() -> HttpFake {
    let claims = json!({
        "sub": SUB,
        "aud": FakePlatform::CLIENT_ID,
        "name": "Ayu Lestari",
        "email": "ayu@example.test",
        "email_verified": true,
        "tenants": vec![sso_tenant("maju-jaya", "user")],
    });

    client::fake()
        .with("sso.example.test/api/oauth/userinfo", move |request: &Request| {
            if request.has_header("authorization", &format!("Bearer {TOKEN}")) {
                client::response().json(claims.clone())
            } else {
                client::response().status(401).json(json!({ "error": "invalid_token" }))
            }
        })
        .with("api/tenants/*/app-access/revocations", |_: &Request| {
            client::response().json(json!({ "revoked": true }))
        })
        .with("api/tenants/*/app-access", |request: &Request| {
            let results: Vec<Value> = request.data()["people"]
                .as_array()
                .unwrap()
                .iter()
                .map(|person| json!({ "email": person["email"], "status": "invited" }))
                .collect();
            client::response().json(json!({ "results": results }))
        })
}

/// Has the caller seen in the tenant, then holding exactly these permissions there.
async fn allow(app: &Application, permissions: &[&str]) {
    app.get("/api/v1/hrms/context").token(TOKEN).await.assert_ok();
    in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq(SUB)).await.unwrap().unwrap();
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
            .await
            .unwrap()
            .unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &tenant, &[], &permissions).await.unwrap();
    })
    .await
}

async fn kept(slug: &str, number: &str, name: &str) -> u64 {
    in_tenant(slug, async || {
        let tenant = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id(slug)),
            create!(Tenant { name: slug, .. }),
        )
        .await
        .unwrap();
        create!(Employee {
            tenant_id: tenant.id,
            employee_number: number,
            full_name: name,
            email: format!("{}@example.test", number.to_lowercase()),
        })
        .await
        .unwrap()
        .id
    })
    .await
}

async fn count() -> u64 {
    in_tenant("maju-jaya", async || Employee::query().count().await.unwrap()).await
}

fn newcomer() -> Value {
    json!({
        "employee_code": "E-010",
        "full_name": "Rina Wati",
        "email": "Rina@Example.test",
        "join_date": "2026-01-05",
        "employment_status": "PKWTT",
    })
}

async fn send(app: &Application, key: &str, body: &Value) -> TestResponse {
    app.post(EMPLOYEES)
        .token(TOKEN)
        .header("idempotency-key", key)
        .json(body)
        .await
}

fn refused(response: &TestResponse, status: u16, code: &str) {
    response
        .assert_status(status)
        .assert_header_contains("cache-control", "no-store")
        .assert_json(json!({ "error": { "code": code } }));
    assert!(response.json()["correlation_id"].is_string());
}

#[laravel::test(app = create)]
async fn the_list_and_a_profile_hold_only_the_callers_tenant(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_VIEW]).await;
    let first = kept("maju-jaya", "E-001", "Andi Pratama").await;
    kept("sentosa", "S-001", "Sari Sentosa").await;
    let theirs = kept("sentosa", "S-002", "Budi Sentosa").await;

    let list = app.get(EMPLOYEES).token(TOKEN).await;
    list.assert_ok()
        .assert_json_path("meta.total", 1)
        .assert_json_path("meta.per_page", 25)
        .assert_json_path("data.0.employee_code", "E-001")
        .assert_json_path("data.0.status", "ACTIVE");

    app.get(format!("{EMPLOYEES}?search=tidak-ada"))
        .token(TOKEN)
        .await
        .assert_json_path("meta.total", 0);
    app.get(format!("{EMPLOYEES}?status=RESIGNED"))
        .token(TOKEN)
        .await
        .assert_json_path("meta.total", 0);
    refused(
        &app.get(format!("{EMPLOYEES}?per_page=101")).token(TOKEN).await,
        422,
        "validation_failed",
    );
    refused(
        &app.get(format!("{EMPLOYEES}?branch_id=1")).token(TOKEN).await,
        422,
        "validation_failed",
    );

    app.get(format!("{EMPLOYEES}/{first}"))
        .token(TOKEN)
        .await
        .assert_ok()
        .assert_json_path("data.full_name", "Andi Pratama");
    // A row of another tenant does not exist here, whatever its number.
    refused(
        &app.get(format!("{EMPLOYEES}/{theirs}")).token(TOKEN).await,
        404,
        "not_found",
    );
}

#[laravel::test(app = create)]
async fn a_call_without_the_token_or_the_permission_is_refused(app: Application) {
    let _fake = platform();
    allow(&app, &[]).await;

    refused(&app.get(EMPLOYEES).await, 401, "unauthenticated");
    refused(&app.get(EMPLOYEES).token(TOKEN).await, 403, "forbidden");
    refused(&send(&app, "0123456789abcdef", &newcomer()).await, 403, "forbidden");
    assert_eq!(count().await, 0);
}

#[laravel::test(app = create)]
async fn a_create_sent_again_is_answered_again_and_not_done_again(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_CREATE]).await;

    refused(
        &app.post(EMPLOYEES).token(TOKEN).json(newcomer()).await,
        422,
        "idempotency_key_required",
    );

    let first = send(&app, "0123456789abcdef", &newcomer()).await;
    first
        .assert_status(201)
        .assert_json_path("data.employee_code", "E-010")
        .assert_json_path("data.email", "rina@example.test")
        .assert_json_path("data.employment_status", "PKWTT");
    let again = send(&app, "0123456789abcdef", &newcomer()).await;
    again.assert_status(201).assert_header("idempotent-replayed", "true");
    assert_eq!(again.json(), first.json());
    assert_eq!(count().await, 1);

    let mut other = newcomer();
    other["employee_code"] = json!("E-011");
    refused(
        &send(&app, "0123456789abcdef", &other).await,
        409,
        "idempotency_conflict",
    );
    let created = audit_trails()
        .await
        .into_iter()
        .filter(|event| event.action == "employee.created")
        .count();
    assert_eq!(created, 1);
}

#[laravel::test(app = create)]
async fn a_refused_create_says_why_and_may_be_corrected_under_the_same_key(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_CREATE]).await;
    kept("maju-jaya", "E-010", "Sudah Ada").await;

    let empty = send(&app, "0123456789abcdef", &json!({})).await;
    refused(&empty, 422, "validation_failed");
    for field in ["employee_code", "full_name", "email", "join_date", "employment_status"] {
        assert!(
            empty.json()["error"]["fields"][field].is_array(),
            "no message for {field}"
        );
    }
    let mut unended = newcomer();
    unended["employment_status"] = json!("PKWT");
    let unended = send(&app, "0123456789abcdef", &unended).await;
    refused(&unended, 422, "validation_failed");
    assert!(unended.json()["error"]["fields"]["contract_end_date"].is_array());

    refused(&send(&app, "0123456789abcdef", &newcomer()).await, 409, "conflict");

    let mut free = newcomer();
    free["employee_code"] = json!("E-012");
    send(&app, "0123456789abcdef", &free).await.assert_status(201);
}

#[laravel::test(app = create)]
async fn a_change_keeps_the_rest_needs_a_reason_and_records_the_employment(app: Application) {
    app.travel_to("2026-12-14T03:00:00Z".parse::<Timestamp>().unwrap());
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_UPDATE, permission::EMPLOYEES_VIEW]).await;
    let id = kept("maju-jaya", "E-001", "Andi Pratama").await;
    let patch = |key: &str, body: Value| {
        app.patch(format!("{EMPLOYEES}/{id}"))
            .token(TOKEN)
            .header("idempotency-key", key)
            .json(&body)
    };

    let unexplained = patch("change-000000000001", json!({ "phone": "0812" })).await;
    refused(&unexplained, 422, "validation_failed");
    assert!(unexplained.json()["error"]["fields"]["reason"].is_array());

    patch(
        "change-000000000002",
        json!({ "phone": "0812", "reason": "Nomor baru" }),
    )
    .await
    .assert_ok()
    .assert_json_path("data.phone", "0812")
    .assert_json_path("data.full_name", "Andi Pratama")
    .assert_json_path("data.email", "e-001@example.test");

    patch(
        "change-000000000003",
        json!({ "employment_status": "PKWT", "contract_end_date": "2027-12-31", "reason": "Kontrak baru" }),
    )
    .await
    .assert_ok()
    .assert_json_path("data.employment_status", "PKWT")
    .assert_json_path("data.contract_end_date", "2027-12-31");
    let changes = in_tenant("maju-jaya", async || EmploymentChange::all().await.unwrap()).await;
    assert_eq!(changes.len(), 1);
}

#[laravel::test(app = create)]
async fn deleting_needs_a_reason(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_DELETE, permission::EMPLOYEES_VIEW]).await;
    let id = kept("maju-jaya", "E-001", "Andi Pratama").await;
    let delete = |key: &str, body: Value| {
        app.delete(format!("{EMPLOYEES}/{id}"))
            .token(TOKEN)
            .header("idempotency-key", key)
            .json(&body)
    };

    refused(
        &delete("delete-000000000001", json!({})).await,
        422,
        "validation_failed",
    );
    delete("delete-000000000002", json!({ "reason": "Data ganda" }))
        .await
        .assert_status(202)
        .assert_json_path("data.status", "queued");
    refused(
        &app.get(format!("{EMPLOYEES}/{id}")).token(TOKEN).await,
        404,
        "not_found",
    );
}

#[laravel::test(app = create)]
async fn a_file_can_be_checked_before_it_is_imported(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_IMPORT]).await;
    let header = "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,status,address";
    let good = format!("{header}\nE-020,Dewi,dewi@example.test,,,,,,2026-01-05,active,\n");
    let bad = format!("{header}\nE-021,,x,,,,,,,active,\n");
    let upload = |key: &str, file: &str, dry_run: &str| {
        app.post(format!("{EMPLOYEES}/imports"))
            .token(TOKEN)
            .header("idempotency-key", key)
            .form([("dry_run", dry_run)])
            .attach("file", Attachment::from_data(file.as_bytes().to_vec(), "k.csv"))
    };

    upload("import-000000000001", &good, "true")
        .await
        .assert_ok()
        .assert_json_path("data.created", 1)
        .assert_json_path("data.dry_run", true);
    assert_eq!(count().await, 0);

    let rejected = upload("import-000000000002", &bad, "false").await;
    refused(&rejected, 422, "validation_failed");
    assert_eq!(rejected.json()["error"]["fields"]["rows"][0]["row"], 2);
    assert_eq!(count().await, 0);

    upload("import-000000000003", &good, "false")
        .await
        .assert_ok()
        .assert_json_path("data.created", 1)
        .assert_json_path("data.dry_run", false);
    assert_eq!(count().await, 1);
    // What was only checked is not in the history of imports.
    let runs = in_tenant("maju-jaya", async || ImportRun::all().await.unwrap()).await;
    assert_eq!(runs.len(), 2);
}

#[laravel::test(app = create)]
async fn an_export_gives_the_file_and_never_identity_numbers(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_EXPORT]).await;
    kept("maju-jaya", "E-001", "Andi Pratama").await;
    let export = |key: &str, body: Value| {
        app.post(format!("{EMPLOYEES}/exports"))
            .token(TOKEN)
            .header("idempotency-key", key)
            .json(&body)
    };

    let file = export(
        "export-000000000001",
        json!({ "format": "CSV", "purpose": "Sinkron payroll bulanan", "fields": ["employee_number", "full_name"] }),
    )
    .await;
    file.assert_ok()
        .assert_header_contains("content-type", "text/csv")
        .assert_header_contains("cache-control", "no-store");
    assert!(file.text().contains("E-001,Andi Pratama"));

    refused(
        &export(
            "export-000000000002",
            json!({ "format": "CSV", "purpose": "Sinkron payroll bulanan", "fields": ["nik"] }),
        )
        .await,
        422,
        "validation_failed",
    );
    refused(
        &export("export-000000000003", json!({ "format": "CSV" })).await,
        422,
        "validation_failed",
    );
}

#[laravel::test(app = renamed)]
async fn the_refusal_of_an_export_of_identity_numbers_names_the_application_as_configured(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_EXPORT]).await;

    let response = app
        .post(format!("{EMPLOYEES}/exports"))
        .token(TOKEN)
        .header("idempotency-key", "export-000000000009")
        .json(json!({ "format": "CSV", "purpose": "Sinkron payroll bulanan", "fields": ["nik"] }))
        .await;

    response.assert_status(422);
    let said = response.json()["error"]["fields"]["fields"].to_string();
    assert!(said.contains("di Acme") && !said.contains("HRMS"), "{said}");
    assert!(said.contains("kolom ekspor"), "{said}");
}

#[laravel::test(app = create)]
async fn login_access_is_invited_and_revoked_with_the_callers_token(app: Application) {
    let fake = platform();
    allow(&app, &[permission::EMPLOYEES_INVITE]).await;
    let id = kept("maju-jaya", "E-001", "Andi Pratama").await;
    let post = |path: &str, key: &str| {
        app.post(format!("{EMPLOYEES}/{id}/{path}"))
            .token(TOKEN)
            .header("idempotency-key", key)
    };

    post("app-access", "invite-000000000001")
        .await
        .assert_status(202)
        .assert_json_path("data.employee_id", id)
        .assert_json_path("data.state", "INVITED");
    fake.assert_sent(|request: &Request| {
        request.url().contains("/app-access") && request.data()["actor_token"] == TOKEN
    });

    post("app-access/revoke", "revoke-000000000001")
        .await
        .assert_status(202)
        .assert_json_path("data.status", "queued");
}

#[laravel::test(app = create)]
async fn another_system_cannot_move_anyone_once_a_structure_is_kept(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_UPDATE, permission::EMPLOYEES_VIEW]).await;
    let id = kept("maju-jaya", "E-001", "Andi Pratama").await;
    in_tenant("maju-jaya", async || {
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
            .await
            .unwrap()
            .unwrap();
        create!(crate::domains::organization::records::Department {
            tenant_id: tenant.id,
            code: "OPS",
            name: "Operasional",
        })
        .await
        .unwrap();
    })
    .await;

    let response = app
        .patch(format!("{EMPLOYEES}/{id}"))
        .token(TOKEN)
        .header("idempotency-key", "change-000000000009")
        .json(json!({ "status": "RESIGNED", "reason": "Keluar" }))
        .await;

    refused(&response, 422, "validation_failed");
    assert!(
        response.json()["error"]["fields"]["status"].is_array(),
        "{}",
        response.text()
    );
}

/// A status the API takes has to be among those its own refusal names.
#[laravel::test(app = create)]
async fn the_refusal_of_an_unknown_status_names_every_status(app: Application) {
    let _fake = platform();
    allow(&app, &[permission::EMPLOYEES_VIEW, permission::EMPLOYEES_EXPORT]).await;
    app.get(format!("{EMPLOYEES}?status=INCOMING"))
        .token(TOKEN)
        .await
        .assert_ok();

    let listed = app.get(format!("{EMPLOYEES}?status=BOGUS")).token(TOKEN).await;
    refused(&listed, 422, "validation_failed");
    assert!(listed.text().contains("INCOMING"), "{}", listed.text());

    let exported = app
        .post(format!("{EMPLOYEES}/exports"))
        .token(TOKEN)
        .header("idempotency-key", "0123456789abcdef")
        .json(json!({ "format": "CSV", "purpose": "Rekap audit internal", "filters": { "status": "BOGUS" } }))
        .await;
    refused(&exported, 422, "validation_failed");
    assert!(exported.text().contains("INCOMING"), "{}", exported.text());
}
