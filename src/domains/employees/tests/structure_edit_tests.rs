//! Once a company keeps departments or positions, a direct edit can fill them in but not move
//! anyone, and nobody leaves without an approved movement.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::domains::organization::records::Department;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

async fn hr(app: &Application, platform: &FakePlatform) -> TestResponse {
    let cookies = sign_in(app, platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions = [
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_UPDATE,
            permission::EMPLOYEES_IMPORT,
        ]
        .map(str::to_owned)
        .to_vec();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    cookies
}

async fn structure() {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await.id;
        for (code, name) in [("OPS", "Operasional"), ("KEU", "Keuangan")] {
            create!(Department {
                tenant_id: tenant,
                code: code,
                name: name,
            })
            .await
            .unwrap();
        }
    })
    .await;
}

async fn andi() -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: "E-001",
            full_name: "Andi",
            email: "andi@example.test",
            department: "Operasional",
            status: EmployeeStatus::Active,
        })
        .await
        .unwrap()
    })
    .await
}

fn save(app: &Application, cookies: &TestResponse, id: u64, changed: &[(&str, &str)]) -> TestRequest {
    let mut fields = vec![
        ("tenant", tenant_id("maju-jaya")),
        ("employee_number", "E-001"),
        ("full_name", "Andi"),
        ("email", "andi@example.test"),
        ("department", "Operasional"),
        ("status", "active"),
        ("reason", "Koreksi"),
    ];
    for (key, value) in changed {
        fields.retain(|(name, _)| name != key);
        fields.push((key, value));
    }
    let body: Vec<(String, String)> = fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();

    app.put(format!("/employees/{id}"))
        .with_cookies_from(cookies)
        .from(&format!("/employees/{id}/edit"))
        .form(body)
}

#[laravel::test(app = create)]
async fn a_direct_edit_fills_in_but_does_not_move(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    structure().await;
    let id = andi().await.id;

    for (changed, field) in [
        (("department", "Keuangan"), "department"),
        (("department", ""), "department"),
        (("status", "resigned"), "status"),
    ] {
        save(&app, &hr, id, &[changed])
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    // A first position is data, and a correction of something else is not held up.
    save(&app, &hr, id, &[("position", "Staf"), ("full_name", "Andi Saja")])
        .await
        .assert_redirect_to(format!("/employees/{id}"));
    let kept = common::in_tenant("maju-jaya", async || Employee::find_or_fail(id).await.unwrap()).await;
    assert_eq!(kept.position.as_deref(), Some("Staf"));
    assert_eq!(kept.department.as_deref(), Some("Operasional"));
}

#[laravel::test(app = create)]
async fn without_a_structure_a_direct_edit_stays_as_it_was(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let id = andi().await.id;

    save(&app, &hr, id, &[("department", "Keuangan")])
        .await
        .assert_redirect_to(format!("/employees/{id}"));
}

#[laravel::test(app = create)]
async fn an_import_does_not_move_anyone_either(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    structure().await;
    andi().await;
    let file = "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,status,address\n\
                E-001,Andi,andi@example.test,,,,Keuangan,,,active,\n";

    app.post("/employee-imports")
        .with_cookies_from(&hr)
        .from("/employee-imports/create")
        .attach(
            "file",
            laravel::http::client::Attachment::from_data(file.as_bytes().to_vec(), "karyawan.csv"),
        )
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_status(422)
        .assert_inertia()
        .equals("row_errors.0.column", "department");
}

#[laravel::test(app = create)]
async fn the_form_is_given_the_names_the_company_keeps(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = hr(&app, &platform).await;
    let id = andi().await.id;

    let form = format!("/employees/{id}/edit");
    app.get(&form)
        .with_cookies_from(&hr)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("structure.departments", 0)
        .has_count("structure.positions", 0);
    structure().await;
    app.get(&form)
        .with_cookies_from(&hr)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("structure.departments", serde_json::json!(["Keuangan", "Operasional"]))
        .has_count("structure.positions", 0);
}
