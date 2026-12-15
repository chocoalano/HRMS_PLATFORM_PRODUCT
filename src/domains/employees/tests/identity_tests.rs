//! The identity and pay numbers of an employee: kept encrypted, shown masked, seen and changed only
//! by those granted, and every time on the record.

use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::infrastructure::postgres_identity_repository::current_index;
use crate::domains::employees::records::Employee;
use crate::domains::employees::{COLUMNS, EmployeeStatus};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

const NIK: &str = "3201123456780004";
const HR: [&str; 4] = [
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_UPDATE,
    permission::EMPLOYEES_EXPORT,
    permission::EMPLOYEES_SENSITIVE,
];

/// Budi, working in Maju Jaya with exactly these permissions.
struct Hr {
    cookies: TestResponse,
}

impl Hr {
    async fn with(app: &Application, platform: &FakePlatform, permissions: &[&str]) -> Self {
        let cookies = sign_in(app, platform, "sub-budi").await;
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

        common::in_tenant("maju-jaya", async || {
            let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
            let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
            access::sync_access(&user, &local_tenant("maju-jaya").await, &[], &permissions)
                .await
                .unwrap();
        })
        .await;

        Self { cookies }
    }

    fn get(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.get(uri.into()).with_cookies_from(&self.cookies)
    }

    fn save(&self, app: &Application, employee: &Employee, fields: &[(&str, &str)]) -> TestRequest {
        let back = format!("/employees/{}/identity/edit", employee.id);
        let body: Vec<(String, String)> = std::iter::once(("tenant", tenant_id("maju-jaya")))
            .chain([("reason", "Melengkapi data")])
            .chain(fields.iter().copied())
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();

        app.put(format!("/employees/{}/identity", employee.id))
            .with_cookies_from(&self.cookies)
            .from(&back)
            .form(body)
    }
}

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

async fn employee(number: &str, status: EmployeeStatus) -> Employee {
    common::in_tenant("maju-jaya", async || {
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: number,
            full_name: format!("Orang {number}"),
            status: status,
        })
        .await
        .unwrap()
    })
    .await
}

/// What the database itself holds for an employee's identity, as text.
async fn stored(employee: &Employee) -> Vec<(String, Option<String>)> {
    common::in_tenant("maju-jaya", async || {
        let id = employee.id as i64;
        db::query!("SELECT data, nik_index FROM employee_identities WHERE employee_id = {id}")
            .select()
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.try_get("data").unwrap(), row.try_get("nik_index").unwrap()))
            .collect()
    })
    .await
}

async fn entries(action: &str) -> Vec<AuditEvent> {
    common::in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn outbox() -> Vec<OutboxEvent> {
    common::in_tenant("maju-jaya", async || OutboxEvent::query().get().await.unwrap()).await
}

fn full() -> Vec<(&'static str, &'static str)> {
    vec![
        ("nik", NIK),
        ("npwp", "091234567890123"),
        ("bpjs_health", "0001234567890"),
        ("bpjs_employment", "12345678901"),
        ("ptkp_status", "K/1"),
        ("bank_name", "Bank Contoh"),
        ("bank_account", "1234567890123456"),
        ("bank_holder", "Orang E-001"),
    ]
}

fn as_json(fields: &[(&str, &str)]) -> Value {
    Value::Object(
        fields
            .iter()
            .map(|(key, value)| ((*key).to_owned(), json!(value)))
            .collect(),
    )
}

#[laravel::test(app = create)]
async fn without_the_permission_the_numbers_can_be_neither_seen_nor_written(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR[..3]).await;
    let person = employee("E-001", EmployeeStatus::Active).await;

    hr.get(&app, format!("/employees/{}/identity/edit", person.id))
        .await
        .assert_forbidden();
    hr.save(&app, &person, &full()).await.assert_forbidden();

    assert!(stored(&person).await.is_empty());
    hr.get(&app, format!("/employees/{}", person.id))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("can.sensitive", false);
}

#[laravel::test(app = create)]
async fn the_numbers_are_stored_encrypted_and_read_back_by_those_granted(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let person = employee("E-001", EmployeeStatus::Active).await;

    hr.save(&app, &person, &full())
        .await
        .assert_redirect_to(format!("/employees/{}", person.id));

    let rows = stored(&person).await;
    assert_eq!(rows.len(), 1);
    let (data, index) = &rows[0];
    for secret in [NIK, "091234567890123", "1234567890123456"] {
        assert!(!data.contains(secret), "`{secret}` is stored in the clear");
        assert_ne!(index.as_deref(), Some(secret));
    }
    hr.get(&app, format!("/employees/{}/identity/edit", person.id))
        .await
        .assert_ok()
        .assert_inertia()
        .component("employees/Identity")
        .equals("identity", as_json(&full()));
}

#[laravel::test(app = create)]
async fn the_employee_page_and_the_export_never_carry_the_full_numbers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let person = employee("E-001", EmployeeStatus::Active).await;
    hr.save(&app, &person, &full()).await.assert_redirect();

    let page = hr.get(&app, format!("/employees/{}", person.id)).await;
    page.assert_ok()
        .assert_inertia()
        .equals("can.sensitive", true)
        .equals("identity.nik", "3201********0004")
        .equals("identity.npwp", "0912*******0123")
        .equals("identity.bpjs_health", "0001*****7890")
        .equals("identity.bpjs_employment", "*******8901")
        .equals("identity.bank_account", "1234********3456")
        .equals("identity.bank_name", "Bank Contoh")
        .equals("identity.ptkp_status", "K/1");
    let export = hr
        .get(&app, "/employee-exports?format=csv&purpose=Rekap+audit+internal")
        .await;
    export.assert_ok();

    for text in [page.text(), export.text()] {
        for secret in [
            NIK,
            "091234567890123",
            "0001234567890",
            "12345678901",
            "1234567890123456",
        ] {
            assert!(!text.contains(secret), "`{secret}` is sent out");
        }
    }
}

#[laravel::test(app = create)]
async fn every_view_and_change_of_the_numbers_is_on_the_record_without_their_values(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let person = employee("E-001", EmployeeStatus::Active).await;

    hr.save(&app, &person, &[("nik", NIK), ("bank_name", "Bank Contoh")])
        .await
        .assert_redirect();
    hr.get(&app, format!("/employees/{}/identity/edit", person.id))
        .await
        .assert_ok();
    hr.save(&app, &person, &[("nik", NIK), ("bank_name", "Bank Contoh")])
        .await
        .assert_redirect();

    let changed = entries("employee.identity_updated").await;
    assert_eq!(changed.len(), 1, "saving the same again writes nothing");
    assert_eq!(changed[0].subject.as_deref(), Some("E-001"));
    assert_eq!(changed[0].meta.0, json!({ "fields": ["nik", "bank_name"] }));
    let viewed = entries("employee.identity_viewed").await;
    assert_eq!(viewed.len(), 1);
    assert_eq!(viewed[0].actor_sub.as_deref(), Some("sub-budi"));

    let events = outbox().await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].name, "hrms.employee.updated.v1");
    assert!(!events[0].payload.0.to_string().contains(NIK));
}

#[laravel::test(app = create)]
async fn a_nik_belongs_to_one_working_employee_of_a_tenant(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let first = employee("E-001", EmployeeStatus::Active).await;
    let second = employee("E-002", EmployeeStatus::Active).await;
    let gone = employee("E-003", EmployeeStatus::Terminated).await;
    hr.save(&app, &first, &[("nik", NIK)]).await.assert_redirect();

    hr.save(&app, &second, &[("nik", NIK)])
        .await
        .assert_redirect_back_with_errors(&["nik"]);
    assert!(stored(&second).await.is_empty());

    // Someone who left does not hold it against anyone, and may carry it on their old record.
    hr.save(&app, &gone, &[("nik", NIK)])
        .await
        .assert_redirect_to(format!("/employees/{}", gone.id));
}

#[laravel::test(app = create)]
async fn a_nik_being_saved_elsewhere_is_waited_for_and_then_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let ours = employee("E-001", EmployeeStatus::Active).await;
    let tenant = common::in_tenant("maju-jaya", async || local_tenant("maju-jaya").await).await;
    let index = current_index(TenantScope::of(&tenant), NIK);
    let tenant_id = tenant.id;

    // Another server halfway through saving it: it has the turn and has not committed.
    let other = common::in_another_session(
        "maju-jaya",
        format!(
            "BEGIN;
             SELECT pg_advisory_xact_lock(1, hashtext('{index}'));
             SELECT pg_sleep(1);
             WITH them AS (
                 INSERT INTO hrms.employees (tenant_id, employee_number, full_name, status, created_at, updated_at)
                 VALUES ({tenant_id}, 'E-900', 'Orang Lain', 'active', now(), now()) RETURNING id
             )
             INSERT INTO hrms.employee_identities (tenant_id, employee_id, data, nik_index)
             SELECT {tenant_id}, id, 'x', '{index}' FROM them;
             COMMIT;"
        ),
    );
    hr.save(&app, &ours, &[("nik", NIK)])
        .await
        .assert_redirect_back_with_errors(&["nik"]);
    other.join().expect("the other session commits");

    assert!(stored(&ours).await.is_empty());
}

#[laravel::test(app = create)]
async fn someone_who_left_cannot_come_back_under_a_nik_now_anothers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let gone = employee("E-001", EmployeeStatus::Terminated).await;
    let current = employee("E-002", EmployeeStatus::Active).await;
    hr.save(&app, &gone, &[("nik", NIK)]).await.assert_redirect();
    hr.save(&app, &current, &[("nik", NIK)]).await.assert_redirect();

    app.put(format!("/employees/{}", gone.id))
        .with_cookies_from(&hr.cookies)
        .from(&format!("/employees/{}/edit", gone.id))
        .form([
            ("tenant", tenant_id("maju-jaya")),
            ("employee_number", "E-001"),
            ("full_name", "Orang E-001"),
            ("email", "lama@example.test"),
            ("status", "active"),
            ("reason", "Masuk kembali"),
        ])
        .await
        .assert_redirect_back_with_errors(&["status"]);

    let status = common::in_tenant("maju-jaya", async || {
        Employee::find_or_fail(gone.id).await.unwrap().status
    })
    .await;
    assert_eq!(status, EmployeeStatus::Terminated);
}

#[laravel::test(app = create)]
async fn a_file_cannot_bring_someone_back_under_a_nik_now_anothers(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &[&HR[..], &[permission::EMPLOYEES_IMPORT]].concat()).await;
    let gone = employee("E-001", EmployeeStatus::Terminated).await;
    let current = employee("E-002", EmployeeStatus::Active).await;
    hr.save(&app, &gone, &[("nik", NIK)]).await.assert_redirect();
    hr.save(&app, &current, &[("nik", NIK)]).await.assert_redirect();
    let file = format!(
        "{}\nE-001,Orang E-001,lama@example.test,,,,,,,active,\n",
        COLUMNS.join(",")
    );

    let page = app
        .post("/employee-imports")
        .with_cookies_from(&hr.cookies)
        .from("/employee-imports/create")
        .attach("file", Attachment::from_data(file.into_bytes(), "karyawan.csv"))
        .form([("tenant", tenant_id("maju-jaya"))])
        .await;

    page.assert_status(422);
    page.assert_inertia()
        .equals("row_errors.0.row", 2)
        .equals("row_errors.0.column", "status");
}

#[laravel::test(app = create)]
async fn a_number_of_the_wrong_shape_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let person = employee("E-001", EmployeeStatus::Active).await;

    for (field, value) in [
        ("nik", "320112345678000"),
        ("nik", "32011234567800AB"),
        ("npwp", "123"),
        ("bpjs_health", "abc"),
        ("bpjs_employment", "1"),
        ("ptkp_status", "K/9"),
        ("bank_account", "12-34"),
    ] {
        hr.save(&app, &person, &[(field, value)])
            .await
            .assert_redirect_back_with_errors(&[field]);
    }

    assert!(stored(&person).await.is_empty());
}

#[laravel::test(app = create)]
async fn a_refused_form_leaves_no_number_in_the_session(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    let person = employee("E-001", EmployeeStatus::Active).await;
    let holder = employee("E-002", EmployeeStatus::Active).await;
    hr.save(&app, &holder, &[("nik", NIK)]).await.assert_redirect();
    let mut wrong = full();
    wrong.retain(|(field, _)| *field != "ptkp_status");

    // Refused by the rules of the form, then by the NIK being another's.
    for refused in [[&wrong[..], &[("ptkp_status", "K/9")]].concat(), full()] {
        let page = hr.save(&app, &person, &refused).await;

        page.assert_session_has_input("tenant", tenant_id("maju-jaya"));
        for (field, _) in full() {
            if field != "ptkp_status" {
                page.assert_session_missing_input(field);
            }
        }
    }
}

#[laravel::test(app = create)]
async fn the_numbers_of_another_tenants_employee_are_out_of_reach(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Hr::with(&app, &platform, &HR).await;
    // Each database numbers its own rows, so this id is nobody's in Maju Jaya.
    let elsewhere = common::in_tenant("sentosa", async || {
        create!(Employee {
            id: 9001,
            tenant_id: local_tenant("sentosa").await.id,
            employee_number: "S-001",
            full_name: "Orang Sentosa",
        })
        .await
        .unwrap()
    })
    .await;

    hr.get(&app, format!("/employees/{}/identity/edit", elsewhere.id))
        .await
        .assert_not_found();
    hr.save(&app, &elsewhere, &[("nik", NIK)]).await.assert_not_found();
}
