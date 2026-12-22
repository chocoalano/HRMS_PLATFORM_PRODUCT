use crate::testing::fixtures as common;

use crate::domains::employees::records::Employee;
use crate::domains::employees::{Conflict, EmployeeDetails, EmployeeStatus, Starting, create_employee};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::Tenant;
use common::{create, platform, sign_in, tenant_id};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::json;
use sso_sas::testing::FakePlatform;

const VIEW: &str = permission::EMPLOYEES_VIEW;
const CREATE: &str = permission::EMPLOYEES_CREATE;
const UPDATE: &str = permission::EMPLOYEES_UPDATE;
const DELETE: &str = permission::EMPLOYEES_DELETE;

/// A signed-in person who works in one tenant.
struct Person {
    cookies: TestResponse,
    sub: &'static str,
}

impl Person {
    fn get(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.get(uri.into()).with_cookies_from(&self.cookies)
    }
}

/// Signs in, works in the tenant and has been seen there, so that permissions can be granted.
async fn work_in(app: &Application, platform: &FakePlatform, sub: &'static str, slug: &str) -> Person {
    let cookies = sign_in(app, platform, sub).await;
    if sub == "sub-sari" {
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id(slug))])
            .await
            .assert_redirect();
    }
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

    Person { cookies, sub }
}

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

/// Replaces what the person holds in the tenant with exactly these permissions.
async fn grant(person: &Person, slug: &str, permissions: &[&str]) {
    common::in_tenant(slug, async || {
        let user = User::first_where(User::sub.eq(person.sub)).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user, &local_tenant(slug).await, &[], &permissions)
            .await
            .unwrap();
    })
    .await
}

async fn employee(slug: &str, number: &str, name: &str) -> Employee {
    common::in_tenant(slug, async || {
        create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: name,
        })
        .await
        .unwrap()
    })
    .await
}

async fn employee_in(slug: &str, number: &str, name: &str, department: &str, status: EmployeeStatus) -> Employee {
    common::in_tenant(slug, async || {
        create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: name,
            department: department,
            status: status,
        })
        .await
        .unwrap()
    })
    .await
}

/// A complete, valid form. `tenant` is the platform tenant the form was opened for.
fn form(slug: &str, number: &str, name: &str) -> Vec<(String, String)> {
    [
        ("tenant", tenant_id(slug)),
        ("employee_number", number),
        ("full_name", name),
        ("status", "active"),
        ("reason", "Perbaikan data"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .chain([(
        "email".to_owned(),
        format!("{}@{slug}.test", number.trim().to_lowercase()),
    )])
    .collect()
}

fn with(mut form: Vec<(String, String)>, key: &str, value: &str) -> Vec<(String, String)> {
    form.retain(|(name, _)| name != key);
    form.push((key.to_owned(), value.to_owned()));

    form
}

/// The employee numbers on the list page, in order.
async fn numbers(app: &Application, person: &Person, uri: String) -> Vec<String> {
    let response = person.get(app, uri).await;
    response.assert_ok();
    let mut numbers = Vec::new();
    response
        .assert_inertia()
        .satisfies("employees.data", |rows: Vec<serde_json::Value>| {
            numbers = rows
                .iter()
                .map(|row| row["employee_number"].as_str().unwrap().to_owned())
                .collect();
            true
        });

    numbers
}

async fn total(app: &Application, person: &Person, uri: &str) -> u64 {
    let response = person.get(app, uri).await;
    response.assert_ok();
    let mut total = 0;
    response.assert_inertia().satisfies("employees.total", |count: u64| {
        total = count;
        true
    });

    total
}

async fn count_in(slug: &str) -> u64 {
    common::in_tenant(slug, async || {
        Employee::query()
            .filter(Employee::tenant_id.eq(local_tenant(slug).await.id))
            .count()
            .await
            .unwrap()
    })
    .await
}

async fn events(action: &str) -> Vec<AuditEvent> {
    common::across_tenants(async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn index_requires_employees_view(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        employee("maju-jaya", "E-001", "Andi Pratama").await;

        budi.get(&app, "/employees").await.assert_forbidden();

        grant(&budi, "maju-jaya", &[VIEW]).await;
        budi.get(&app, "/employees")
            .await
            .assert_ok()
            .assert_inertia()
            .component("employees/Index")
            .has_count("employees.data", 1)
            .equals("employees.data.0.employee_number", "E-001")
            .equals("employees.data.0.full_name", "Andi Pratama")
            .equals("employees.total", 1)
            .equals("employees.current_page", 1)
            .equals("employees.last_page", 1)
            .has_count("statuses", 5);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_guest_is_sent_to_sign_in(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/employees").await.assert_redirect_contains("/login");
        app.post("/employees")
            .form(form("maju-jaya", "E-001", "Andi"))
            .await
            .assert_redirect_contains("/login");
    })
    .await;
}

#[laravel::test(app = create)]
async fn index_lists_only_the_active_tenant(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[VIEW]).await;
        grant(&sari, "sentosa", &[VIEW]).await;
        employee("maju-jaya", "E-001", "Andi Pratama").await;
        employee("sentosa", "E-001", "Orang Sentosa").await;
        employee("sentosa", "S-777", "Rahasia Sentosa").await;

        let page = sari.get(&app, "/employees").await;
        page.assert_ok();
        page.assert_inertia()
            .has_count("employees.data", 1)
            .equals("employees.total", 1);
        // The tenant switcher names Sentosa; none of its employees show.
        page.assert_dont_see("Orang Sentosa")
            .assert_dont_see("Rahasia Sentosa")
            .assert_dont_see("S-777");

        // A tenant's number is free in another: both tenants hold E-001.
        app.post("/workspace")
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_redirect();
        let page = sari.get(&app, "/employees").await;
        page.assert_ok();
        page.assert_inertia().has_count("employees.data", 2);
        page.assert_dont_see("Andi Pratama");
    })
    .await;
}

#[laravel::test(app = create)]
async fn permission_in_one_tenant_gives_nothing_in_the_other(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[VIEW, CREATE, UPDATE, DELETE]).await;
        let theirs = employee("sentosa", "S-001", "Orang Sentosa").await;

        app.post("/workspace")
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_redirect();
        app.get("/dashboard").with_cookies_from(&sari.cookies).await.assert_ok();

        sari.get(&app, "/employees").await.assert_forbidden();
        sari.get(&app, "/employees/create").await.assert_forbidden();
        sari.get(&app, format!("/employees/{}", theirs.id))
            .await
            .assert_forbidden();
        sari.get(&app, format!("/employees/{}/edit", theirs.id))
            .await
            .assert_forbidden();
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(form("sentosa", "S-002", "Baru"))
            .await
            .assert_forbidden();
        app.put(format!("/employees/{}", theirs.id))
            .with_cookies_from(&sari.cookies)
            .form(with(form("sentosa", "S-001", "Diubah"), "tenant", tenant_id("sentosa")))
            .await
            .assert_forbidden();
        app.delete(format!("/employees/{}", theirs.id))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa")), ("reason", "Data ganda")])
            .await
            .assert_forbidden();

        assert_eq!(count_in("sentosa").await, 1);
        let unchanged = common::in_tenant("sentosa", async || Employee::find_or_fail(theirs.id).await.unwrap()).await;
        assert_eq!(unchanged.full_name, "Orang Sentosa");
        assert!(unchanged.deleted_at.is_none());
        assert!(common::audit_trails().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn every_action_needs_its_own_permission(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        let target = employee("maju-jaya", "E-001", "Andi Pratama").await;
        let put = |app: &Application| {
            app.put(format!("/employees/{}", target.id))
                .with_cookies_from(&budi.cookies)
                .form(form("maju-jaya", "E-001", "Diubah"))
        };

        // Each permission opens exactly its own actions.
        grant(&budi, "maju-jaya", &[VIEW]).await;
        budi.get(&app, "/employees/create").await.assert_forbidden();
        budi.get(&app, format!("/employees/{}/edit", target.id))
            .await
            .assert_forbidden();
        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-002", "Baru"))
            .await
            .assert_forbidden();
        put(&app).await.assert_forbidden();
        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await
            .assert_forbidden();
        budi.get(&app, format!("/employees/{}", target.id)).await.assert_ok();

        grant(&budi, "maju-jaya", &[CREATE]).await;
        budi.get(&app, "/employees").await.assert_forbidden();
        budi.get(&app, "/employees/create").await.assert_ok();
        put(&app).await.assert_forbidden();

        grant(&budi, "maju-jaya", &[UPDATE]).await;
        budi.get(&app, format!("/employees/{}/edit", target.id))
            .await
            .assert_ok();
        budi.get(&app, "/employees/create").await.assert_forbidden();
        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await
            .assert_forbidden();

        grant(&budi, "maju-jaya", &[DELETE]).await;
        put(&app).await.assert_forbidden();
        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await
            .assert_redirect();
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_forbidden_person_gets_403_even_with_an_invalid_form(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;

        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .from("/employees/create")
            .form([("tenant", tenant_id("maju-jaya"))])
            .await
            .assert_forbidden();
    })
    .await;
}

#[laravel::test(app = create)]
async fn search_filter_and_pagination(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[VIEW]).await;
        for number in 1..=30 {
            employee("maju-jaya", &format!("E-{number:03}"), &format!("Karyawan {number}")).await;
        }

        budi.get(&app, "/employees")
            .await
            .assert_inertia()
            .has_count("employees.data", 25)
            .equals("employees.total", 30)
            .equals("employees.last_page", 2)
            .equals("employees.data.0.employee_number", "E-001")
            .equals("employees.data.24.employee_number", "E-025");
        budi.get(&app, "/employees?page=2")
            .await
            .assert_inertia()
            .has_count("employees.data", 5)
            .equals("employees.current_page", 2)
            .equals("employees.data.0.employee_number", "E-026")
            .equals("filters.page", 2);
        // A page that does not exist, or a bookmark that makes no sense, is an empty or first page.
        budi.get(&app, "/employees?page=9")
            .await
            .assert_ok()
            .assert_inertia()
            .has_count("employees.data", 0);
        budi.get(&app, "/employees?page=0")
            .await
            .assert_ok()
            .assert_inertia()
            .equals("employees.current_page", 1);
        budi.get(&app, "/employees?page=abc&status=bogus")
            .await
            .assert_ok()
            .assert_inertia()
            .equals("employees.current_page", 1)
            .equals("employees.total", 30);
    })
    .await;
}

#[laravel::test(app = create)]
async fn search_matches_number_name_and_email_in_any_case(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[VIEW]).await;
        employee("maju-jaya", "A-100", "Siti Rahayu").await;
        employee("maju-jaya", "B-200", "Budi Hartono").await;
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "C-300",
            full_name: "Candra",
            email: "Candra.W@Example.Test",
        })
        .await
        .unwrap();

        let found = |query: &'static str| numbers(&app, &budi, format!("/employees?q={query}"));

        assert_eq!(found("b-2").await, ["B-200"]);
        assert_eq!(found("SITI").await, ["A-100"]);
        assert_eq!(found("hartO").await, ["B-200"]);
        assert_eq!(found("candra.w@EXAMPLE").await, ["C-300"]);
        assert_eq!(found("zzz").await, Vec::<String>::new());
        // `%` and `_` are plain characters, not wildcards.
        assert_eq!(found("%25").await, Vec::<String>::new());
        assert_eq!(found("A_1").await, Vec::<String>::new());
    })
    .await;
}

#[laravel::test(app = create)]
async fn status_and_department_filters_combine_and_deleted_rows_are_hidden(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[VIEW]).await;
        employee_in("maju-jaya", "E-1", "Satu", "Keuangan", EmployeeStatus::Active).await;
        employee_in("maju-jaya", "E-2", "Dua", "Keuangan", EmployeeStatus::Inactive).await;
        employee_in("maju-jaya", "E-3", "Tiga", "Produksi", EmployeeStatus::Active).await;
        employee_in("maju-jaya", "E-4", "Empat", "Keuangan", EmployeeStatus::Terminated).await;
        let mut gone = employee_in("maju-jaya", "E-5", "Lima", "Keuangan", EmployeeStatus::Active).await;
        laravel::model::update!(gone {
            deleted_at: laravel::now().timestamp()
        })
        .await
        .unwrap();

        let total = |uri: &'static str| total(&app, &budi, uri);

        assert_eq!(total("/employees").await, 4);
        assert_eq!(total("/employees?status=active").await, 2);
        assert_eq!(total("/employees?status=inactive").await, 1);
        assert_eq!(total("/employees?department=Keuangan").await, 3);
        // The whole name, in any case; part of it is not enough.
        assert_eq!(total("/employees?department=keuangan").await, 3);
        assert_eq!(total("/employees?department=KEUANGAN").await, 3);
        assert_eq!(total("/employees?department=keu").await, 0);
        assert_eq!(total("/employees?department=Keuangan&status=active").await, 1);
        assert_eq!(total("/employees?department=Keuangan&status=active&q=satu").await, 1);
        assert_eq!(total("/employees?department=Keuangan&status=active&q=tiga").await, 0);
        assert_eq!(total("/employees?q=lima").await, 0);

        budi.get(&app, "/employees?status=active&department=Keuangan&q=sat")
            .await
            .assert_inertia()
            .equals("filters.status", "active")
            .equals("filters.department", "Keuangan")
            .equals("filters.q", "sat");
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_create_form_carries_the_tenant_it_was_opened_for(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE, UPDATE]).await;
        let target = employee("maju-jaya", "E-001", "Andi").await;

        budi.get(&app, "/employees/create")
            .await
            .assert_ok()
            .assert_inertia()
            .component("employees/Form")
            .equals("tenant", tenant_id("maju-jaya"))
            .equals("employee", serde_json::Value::Null)
            .has_count("statuses", 5);
        budi.get(&app, format!("/employees/{}/edit", target.id))
            .await
            .assert_ok()
            .assert_inertia()
            .component("employees/Form")
            .equals("tenant", tenant_id("maju-jaya"))
            .equals("employee.employee_number", "E-001")
            .equals("employee.full_name", "Andi")
            .equals("employee.email", serde_json::Value::Null);
    })
    .await;
}

#[laravel::test(app = create)]
async fn store_validates_required_fields_in_indonesian(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE]).await;
        let post = |body: Vec<(String, String)>| {
            app.post("/employees")
                .with_cookies_from(&budi.cookies)
                .from("/employees/create")
                .form(body)
        };

        post(vec![("tenant".into(), tenant_id("maju-jaya").into())])
            .await
            .assert_redirect_back_with_errors(&["employee_number", "full_name", "status"])
            .assert_invalid_messages(&[
                ("employee_number", "Nomor karyawan wajib diisi."),
                ("full_name", "Nama lengkap wajib diisi."),
            ]);

        let bad = with(form("maju-jaya", "E-1", "Andi"), "email", "bukan-email");
        post(bad)
            .await
            .assert_redirect_back_with_errors(&["email"])
            .assert_invalid_messages(&[("email", "Masukkan alamat email yang valid.")])
            .assert_valid(&["employee_number", "full_name"]);

        let bad = with(form("maju-jaya", "E-1", "Andi"), "status", "retired");
        post(bad)
            .await
            .assert_redirect_back_with_errors(&["status"])
            .assert_invalid_messages(&[("status", "Status tidak valid.")]);

        let bad = with(form("maju-jaya", "E-1", "Andi"), "birth_date", "31/12/1990");
        post(bad)
            .await
            .assert_redirect_back_with_errors(&["birth_date"])
            .assert_invalid_messages(&[("birth_date", "Tanggal lahir tidak valid.")]);
        let bad = with(form("maju-jaya", "E-1", "Andi"), "hire_date", "2024-13-45");
        post(bad)
            .await
            .assert_redirect_back_with_errors(&["hire_date"])
            .assert_invalid_messages(&[("hire_date", "Tanggal masuk tidak valid.")]);

        let bad = with(form("maju-jaya", "E-1", "Andi"), "gender", "other");
        post(bad)
            .await
            .assert_redirect_back_with_errors(&["gender"])
            .assert_invalid_messages(&[("gender", "Jenis kelamin tidak valid.")]);

        let too_long = |key: &str, length: usize| with(form("maju-jaya", "E-1", "Andi"), key, &"x".repeat(length));
        for (key, limit) in [
            ("employee_number", 32),
            ("full_name", 160),
            ("phone", 32),
            ("department", 120),
            ("position", 120),
            ("address", 500),
        ] {
            post(too_long(key, limit + 1))
                .await
                .assert_redirect_back_with_errors(&[key])
                .assert_invalid_messages(&[(key, &format!("paling banyak {limit} karakter"))]);
            post(too_long(key, limit)).await.assert_redirect();
            let stored = Employee::query()
                .order_by(Employee::id.desc())
                .first()
                .await
                .unwrap()
                .unwrap();
            stored.delete().await.unwrap();
        }
        let long_email = format!("{}@example.test", "a".repeat(150));
        post(with(form("maju-jaya", "E-1", "Andi"), "email", &long_email))
            .await
            .assert_redirect_back_with_errors(&["email"])
            .assert_invalid_messages(&[("email", "paling banyak 160 karakter")]);

        // Only the accepted submissions of the length checks were stored, none of the rejected ones.
        assert_eq!(count_in("maju-jaya").await, 0);
        assert!(events("employee.created").await.len() == 6);
    })
    .await;
}

#[laravel::test(app = create)]
async fn store_creates_in_the_active_tenant_and_normalises_text(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE, VIEW]).await;

        let mut body = form("maju-jaya", "  E-001  ", "  Andi Pratama ");
        body.extend(
            [
                ("email", "  Andi.Pratama@Example.TEST "),
                ("phone", "0812"),
                ("birth_date", "1990-05-17"),
                ("hire_date", "2020-01-02"),
                ("gender", "male"),
                ("department", "Keuangan"),
                ("position", "Staf"),
                ("address", "Jl. Merdeka 1"),
                ("status", "inactive"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        let response = app.post("/employees").with_cookies_from(&budi.cookies).form(body).await;

        let saved = Employee::query().first().await.unwrap().unwrap();
        response.assert_redirect_to(format!("/employees/{}", saved.id));
        assert_eq!(saved.tenant_id, local_tenant("maju-jaya").await.id);
        assert_eq!(saved.employee_number, "E-001");
        assert_eq!(saved.full_name, "Andi Pratama");
        assert_eq!(saved.email.as_deref(), Some("andi.pratama@example.test"));
        assert_eq!(saved.phone.as_deref(), Some("0812"));
        assert_eq!(saved.birth_date.unwrap().to_string(), "1990-05-17");
        assert_eq!(saved.hire_date.unwrap().to_string(), "2020-01-02");
        assert_eq!(saved.gender.as_deref(), Some("male"));
        assert_eq!(saved.department.as_deref(), Some("Keuangan"));
        assert_eq!(saved.position.as_deref(), Some("Staf"));
        assert_eq!(saved.address.as_deref(), Some("Jl. Merdeka 1"));
        assert_eq!(saved.status, EmployeeStatus::Inactive);
        assert!(saved.user_id.is_none());
        assert!(saved.deleted_at.is_none());

        // The optional fields may be left out or sent blank.
        let response = app
            .post("/employees")
            .with_cookies_from(&budi.cookies)
            .form(with(form("maju-jaya", "E-002", "Siti"), "phone", "   "))
            .await;
        let second = Employee::query()
            .order_by(Employee::id.desc())
            .first()
            .await
            .unwrap()
            .unwrap();
        response.assert_redirect_to(format!("/employees/{}", second.id));
        assert!(second.phone.is_none());
        assert!(second.department.is_none());
    })
    .await;
}

#[laravel::test(app = create)]
async fn store_rejects_a_duplicate_number_in_the_same_tenant_only(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[CREATE]).await;
        grant(&sari, "sentosa", &[CREATE]).await;
        employee("sentosa", "E-001", "Orang Sentosa").await;
        employee("maju-jaya", "E-010", "Sudah Ada").await;

        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .from("/employees/create")
            .form(form("maju-jaya", "E-010", "Kembar"))
            .await
            .assert_redirect_back_with_errors(&["employee_number"])
            .assert_invalid_messages(&[("employee_number", "Nomor karyawan sudah dipakai.")]);
        assert_eq!(count_in("maju-jaya").await, 1);

        // E-001 is taken in Sentosa, not here.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .from("/employees/create")
            .form(form("maju-jaya", "E-001", "Orang Baru"))
            .await
            .assert_redirect();
        assert_eq!(count_in("maju-jaya").await, 2);
        assert_eq!(count_in("sentosa").await, 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_deleted_employees_number_stays_taken(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE]).await;
        let mut gone = employee("maju-jaya", "E-010", "Sudah Pergi").await;
        laravel::model::update!(gone {
            deleted_at: laravel::now().timestamp()
        })
        .await
        .unwrap();

        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .from("/employees/create")
            .form(form("maju-jaya", "E-010", "Pengganti"))
            .await
            .assert_redirect_back_with_errors(&["employee_number"])
            .assert_invalid_messages(&[("employee_number", "Nomor karyawan sudah dipakai.")]);
        assert_eq!(count_in("maju-jaya").await, 1);
        assert!(events("employee.created").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn store_ignores_tenant_user_and_deleted_at_from_the_form(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE]).await;
        let other = local_tenant("sentosa").await;
        let budi_user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();

        let mut body = form("maju-jaya", "E-001", "Andi");
        body.extend([
            ("tenant_id".to_owned(), other.id.to_string()),
            ("user_id".to_owned(), budi_user.id.to_string()),
            ("deleted_at".to_owned(), "2024-01-01T00:00:00Z".to_owned()),
            ("id".to_owned(), "9999".to_owned()),
        ]);
        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .form(body)
            .await
            .assert_redirect();

        let saved = Employee::query().first().await.unwrap().unwrap();
        assert_eq!(saved.tenant_id, local_tenant("maju-jaya").await.id);
        assert_ne!(saved.id, 9999);
        assert!(saved.user_id.is_none());
        assert!(saved.deleted_at.is_none());
        assert_eq!(count_in("sentosa").await, 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn show_and_edit_render_the_employee(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[VIEW]).await;
        let target = employee_in("maju-jaya", "E-001", "Andi Pratama", "Keuangan", EmployeeStatus::Active).await;

        budi.get(&app, format!("/employees/{}", target.id))
            .await
            .assert_ok()
            .assert_inertia()
            .component("employees/Show")
            .equals("employee.id", target.id)
            .equals("employee.employee_number", "E-001")
            .equals("employee.department", "Keuangan")
            .equals("employee.status", "active")
            .equals("employee.email", serde_json::Value::Null)
            .missing("employee.tenant_id")
            .missing("employee.deleted_at");
    })
    .await;
}

#[laravel::test(app = create)]
async fn update_changes_fields_but_never_tenant_id(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[UPDATE]).await;
        let other = local_tenant("sentosa").await;
        let target = employee_in("maju-jaya", "E-001", "Andi", "Keuangan", EmployeeStatus::Active).await;
        let budi_user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();

        let mut body = with(form("maju-jaya", "E-001", "Andi Pratama"), "department", "Produksi");
        body.extend([
            ("email".to_owned(), "Andi@Example.Test".to_owned()),
            ("status".to_owned(), "terminated".to_owned()),
            ("tenant_id".to_owned(), other.id.to_string()),
            ("user_id".to_owned(), budi_user.id.to_string()),
            ("deleted_at".to_owned(), "2024-01-01T00:00:00Z".to_owned()),
        ]);
        let response = app
            .put(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form(with(body, "status", "terminated"))
            .await;
        response
            .assert_status(303)
            .assert_redirect_to(format!("/employees/{}", target.id));

        let saved = Employee::find_or_fail(target.id).await.unwrap();
        assert_eq!(saved.full_name, "Andi Pratama");
        assert_eq!(saved.department.as_deref(), Some("Produksi"));
        assert_eq!(saved.email.as_deref(), Some("andi@example.test"));
        assert_eq!(saved.status, EmployeeStatus::Terminated);
        assert_eq!(saved.tenant_id, local_tenant("maju-jaya").await.id);
        assert!(saved.user_id.is_none());
        assert!(saved.deleted_at.is_none());
        assert_eq!(count_in("sentosa").await, 0);

        // A full form replaces the record: what is left blank is cleared.
        app.patch(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-001", "Andi Pratama"))
            .await
            .assert_status(303);
        let saved = Employee::find_or_fail(target.id).await.unwrap();
        assert!(saved.department.is_none());
        assert_eq!(saved.email.as_deref(), Some("e-001@maju-jaya.test"));
    })
    .await;
}

#[laravel::test(app = create)]
async fn update_may_keep_its_own_number_but_not_take_another(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[UPDATE]).await;
        let first = employee("maju-jaya", "E-001", "Satu").await;
        employee("maju-jaya", "E-002", "Dua").await;
        let mut gone = employee("maju-jaya", "E-003", "Tiga").await;
        laravel::model::update!(gone {
            deleted_at: laravel::now().timestamp()
        })
        .await
        .unwrap();

        app.put(format!("/employees/{}", first.id))
            .with_cookies_from(&budi.cookies)
            .from(&format!("/employees/{}/edit", first.id))
            .form(form("maju-jaya", "E-002", "Satu"))
            .await
            .assert_redirect_back_with_errors(&["employee_number"])
            .assert_invalid_messages(&[("employee_number", "Nomor karyawan sudah dipakai.")]);
        app.put(format!("/employees/{}", first.id))
            .with_cookies_from(&budi.cookies)
            .from(&format!("/employees/{}/edit", first.id))
            .form(form("maju-jaya", "E-003", "Satu"))
            .await
            .assert_redirect_back_with_errors(&["employee_number"]);
        assert_eq!(Employee::find_or_fail(first.id).await.unwrap().employee_number, "E-001");

        app.put(format!("/employees/{}", first.id))
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-001", "Satu Baru"))
            .await
            .assert_status(303);
        app.put(format!("/employees/{}", first.id))
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-004", "Satu Baru"))
            .await
            .assert_status(303);
        assert_eq!(Employee::find_or_fail(first.id).await.unwrap().employee_number, "E-004");
    })
    .await;
}

#[laravel::test(app = create)]
async fn destroy_soft_deletes_and_hides_it(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[DELETE, VIEW, UPDATE]).await;
        let target = employee("maju-jaya", "E-001", "Andi").await;
        employee("maju-jaya", "E-002", "Siti").await;

        let response = app
            .delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await;
        response.assert_status(303).assert_redirect_to("/employees");

        // The row stays, marked, so its number is still reserved.
        let row = Employee::find_or_fail(target.id).await.unwrap();
        assert!(row.deleted_at.is_some());
        assert_eq!(count_in("maju-jaya").await, 2);

        budi.get(&app, "/employees")
            .await
            .assert_inertia()
            .has_count("employees.data", 1)
            .equals("employees.total", 1)
            .equals("employees.data.0.employee_number", "E-002");
        budi.get(&app, format!("/employees/{}", target.id))
            .await
            .assert_not_found();
        budi.get(&app, format!("/employees/{}/edit", target.id))
            .await
            .assert_not_found();
        app.put(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-001", "Hidup Lagi"))
            .await
            .assert_not_found();
        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await
            .assert_not_found();

        let row = Employee::find_or_fail(target.id).await.unwrap();
        assert_eq!(row.full_name, "Andi");
        assert_eq!(events("employee.deleted").await.len(), 1);
        assert!(events("employee.updated").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn destroy_reads_the_tenant_from_a_json_body_as_inertia_sends_it(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[DELETE, VIEW]).await;
        let target = employee("maju-jaya", "E-001", "Andi").await;
        let inertia_delete = |tenant: &str| {
            app.delete(format!("/employees/{}", target.id))
                .with_cookies_from(&budi.cookies)
                .header("x-inertia", "true")
                .header("content-type", "application/json")
                .body(json!({ "tenant": tenant, "reason": "Data ganda" }).to_string())
        };

        inertia_delete(tenant_id("sentosa")).await.assert_status(409);
        assert!(Employee::find_or_fail(target.id).await.unwrap().deleted_at.is_none());

        inertia_delete(tenant_id("maju-jaya"))
            .await
            .assert_status(303)
            .assert_redirect_to("/employees");
        assert!(Employee::find_or_fail(target.id).await.unwrap().deleted_at.is_some());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_employee_of_another_tenant_is_not_found(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[VIEW, CREATE, UPDATE, DELETE]).await;
        // Each database numbers its own rows. The filler keeps the id asked for below one that only
        // the other tenant holds.
        employee("sentosa", "S-000", "Pengisi").await;
        let theirs = employee("sentosa", "S-001", "Orang Sentosa").await;
        let nobody = theirs.id + 1000;
        let mine = employee("maju-jaya", "E-001", "Andi").await;
        assert_ne!(mine.id, theirs.id);
        sari.get(&app, format!("/employees/{}", mine.id)).await.assert_ok();

        // A record of another tenant answers exactly as one that does not exist: nothing tells them apart.
        let show = sari.get(&app, format!("/employees/{}", theirs.id)).await;
        show.assert_not_found().assert_dont_see("Orang Sentosa");
        let absent = sari.get(&app, format!("/employees/{nobody}")).await;
        absent.assert_not_found();
        // Only the address asked for differs.
        let (show, absent) = (show.assert_inertia(), absent.assert_inertia());
        assert_eq!(show.page().component, absent.page().component);
        assert_eq!(show.page().props, absent.page().props);
        sari.get(&app, format!("/employees/{}/edit", theirs.id))
            .await
            .assert_not_found();

        let update = app
            .put(format!("/employees/{}", theirs.id))
            .with_cookies_from(&sari.cookies)
            .form(form("maju-jaya", "S-001", "Dibajak"))
            .await;
        update.assert_not_found();
        let destroy = app
            .delete(format!("/employees/{}", theirs.id))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await;
        destroy.assert_not_found();

        let unchanged = common::in_tenant("sentosa", async || Employee::find_or_fail(theirs.id).await.unwrap()).await;
        assert_eq!(unchanged.full_name, "Orang Sentosa");
        assert_eq!(unchanged.tenant_id, local_tenant("sentosa").await.id);
        assert!(unchanged.deleted_at.is_none());
        assert!(common::audit_trails().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_form_opened_for_another_tenant_writes_nothing(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[VIEW, CREATE, UPDATE, DELETE]).await;
        // Sari also belongs to Sentosa and may be a stale tab there, so her permissions there are no excuse.
        grant(&sari, "sentosa", &[VIEW, CREATE, UPDATE, DELETE]).await;
        let mine = employee("maju-jaya", "E-001", "Andi").await;

        // The tab was opened while working in Sentosa, but the active tenant is now Maju Jaya.
        let stale = tenant_id("sentosa");
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(with(form("maju-jaya", "E-002", "Baru"), "tenant", stale))
            .await
            .assert_status(409);
        app.put(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .form(with(form("maju-jaya", "E-001", "Diubah"), "tenant", stale))
            .await
            .assert_status(409);
        app.delete(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", stale), ("reason", "Data ganda")])
            .await
            .assert_status(409);

        // A form that does not say which tenant it was opened for is not trusted either.
        let without: Vec<(String, String)> = form("maju-jaya", "E-002", "Baru")
            .into_iter()
            .filter(|(key, _)| key != "tenant")
            .collect();
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(without.clone())
            .await
            .assert_status(409);
        app.put(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .form(without)
            .await
            .assert_status(409);
        app.delete(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .await
            .assert_status(409);
        app.delete(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", ""), ("reason", "Data ganda")])
            .await
            .assert_status(409);

        assert_eq!(count_in("maju-jaya").await, 1);
        assert_eq!(count_in("sentosa").await, 0);
        let unchanged = Employee::find_or_fail(mine.id).await.unwrap();
        assert_eq!(unchanged.full_name, "Andi");
        assert!(unchanged.deleted_at.is_none());
        assert!(common::audit_trails().await.is_empty());

        // The same requests for the right tenant go through.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(form("maju-jaya", "E-002", "Baru"))
            .await
            .assert_redirect();
        assert_eq!(count_in("maju-jaya").await, 2);
    })
    .await;
}

#[laravel::test(app = create)]
async fn writes_to_the_picker_answer_303(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        // Sari has two tenants and has not chosen one, so every request of hers goes to the picker.
        let cookies = sign_in(&app, &platform, "sub-sari").await;
        let target = employee("maju-jaya", "E-001", "Andi").await;

        app.put(format!("/employees/{}", target.id))
            .with_cookies_from(&cookies)
            .form(form("maju-jaya", "E-001", "Diubah"))
            .await
            .assert_status(303)
            .assert_redirect_to("/workspaces");
        app.patch(format!("/employees/{}", target.id))
            .with_cookies_from(&cookies)
            .form(form("maju-jaya", "E-001", "Diubah"))
            .await
            .assert_status(303)
            .assert_redirect_to("/workspaces");
        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await
            .assert_status(303)
            .assert_redirect_to("/workspaces");
        app.post("/employees")
            .with_cookies_from(&cookies)
            .form(form("maju-jaya", "E-002", "Baru"))
            .await
            .assert_status(303)
            .assert_redirect_to("/workspaces");

        assert_eq!(Employee::find_or_fail(target.id).await.unwrap().full_name, "Andi");
        assert_eq!(count_in("maju-jaya").await, 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn every_write_is_audited(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE, UPDATE, DELETE]).await;
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let tenant = local_tenant("maju-jaya").await;

        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .form(with(form("maju-jaya", "E-001", "Andi Pratama"), "phone", "0812"))
            .await
            .assert_redirect();
        let target = Employee::query().first().await.unwrap().unwrap();

        app.put(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form(with(
                with(form("maju-jaya", "E-001", "Andi Prasetyo"), "phone", "0812"),
                "department",
                "Keuangan",
            ))
            .await
            .assert_status(303);

        // Saving nothing new is not an event.
        app.put(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form(with(
                with(form("maju-jaya", "E-001", "Andi Prasetyo"), "phone", "0812"),
                "department",
                "Keuangan",
            ))
            .await
            .assert_status(303);

        // A new number is traced back to the old one.
        app.put(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form(with(
                with(
                    with(form("maju-jaya", "E-009", "Andi Prasetyo"), "phone", "0812"),
                    "email",
                    "e-001@maju-jaya.test",
                ),
                "department",
                "Keuangan",
            ))
            .await
            .assert_status(303);

        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await
            .assert_status(303);

        let all = AuditEvent::query().order_by(AuditEvent::id.asc()).get().await.unwrap();
        let actions: Vec<&str> = all.iter().map(|event| event.action.as_str()).collect();
        assert_eq!(
            actions,
            [
                "employee.created",
                "employee.updated",
                "employee.updated",
                "employee.deleted"
            ]
        );
        let subjects: Vec<Option<&str>> = all.iter().map(|event| event.subject.as_deref()).collect();
        assert_eq!(subjects, [Some("E-001"), Some("E-001"), Some("E-009"), Some("E-009")]);
        for event in &all {
            assert_eq!(event.tenant_id, tenant.id);
            assert_eq!(event.actor_user_id, Some(user.id));
        }
        assert_eq!(all[0].meta.0, json!({ "employee_number": "E-001" }));
        assert_eq!(all[1].meta.0, json!({ "fields": ["full_name", "department"] }));
        assert_eq!(
            all[2].meta.0,
            json!({ "fields": ["employee_number"], "employee_number_before": "E-001" })
        );
        assert_eq!(all[3].meta.0, json!({ "employee_number": "E-009" }));

        // The trail names what changed, never what it was changed to.
        for event in &all {
            let text = event.meta.0.to_string();
            assert!(!text.contains("Andi"));
            assert!(!text.contains("0812"));
            assert!(!text.contains("Keuangan"));
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_rejected_write_leaves_no_audit_event(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE]).await;

        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .from("/employees/create")
            .form(vec![("tenant".to_owned(), tenant_id("maju-jaya").to_owned())])
            .await
            .assert_redirect_back_with_errors(&["employee_number"]);

        assert!(common::audit_trails().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn pages_are_told_what_the_person_may_do(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        let target = employee("maju-jaya", "E-001", "Andi").await;

        grant(&budi, "maju-jaya", &[VIEW, UPDATE]).await;
        budi.get(&app, "/employees")
            .await
            .assert_inertia()
            .equals("can.create", false)
            .equals("can.update", true)
            .equals("can.delete", false)
            .equals("tenant", tenant_id("maju-jaya"));
        budi.get(&app, format!("/employees/{}", target.id))
            .await
            .assert_inertia()
            .equals("tenant", tenant_id("maju-jaya"))
            .equals("can.update", true)
            .equals("can.delete", false);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_stale_tab_is_refused_even_when_its_fields_are_wrong(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[VIEW, CREATE, UPDATE, DELETE]).await;
        let mine = employee("maju-jaya", "E-001", "Andi").await;
        let stale = tenant_id("sentosa");

        // An invalid body must not turn into "fix the errors and send it again" in the wrong tenant.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .from("/employees/create")
            .form([("tenant", stale), ("employee_number", ""), ("status", "retired")])
            .await
            .assert_status(409);
        app.put(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .from(&format!("/employees/{}/edit", mine.id))
            .form([("tenant", stale), ("full_name", ""), ("email", "bukan-email")])
            .await
            .assert_status(409);
        app.patch(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", stale)])
            .await
            .assert_status(409);
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form([("employee_number", "")])
            .await
            .assert_status(409);
        app.delete(format!("/employees/{}", mine.id))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", stale), ("reason", "Data ganda"), ("junk", "x")])
            .await
            .assert_status(409);
        // Not even an id of this tenant that does not exist (or is another tenant's) is told apart first.
        app.delete(format!("/employees/{}", mine.id + 1000))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", stale), ("reason", "Data ganda")])
            .await
            .assert_status(409);

        assert_eq!(count_in("maju-jaya").await, 1);
        assert_eq!(Employee::find_or_fail(mine.id).await.unwrap().full_name, "Andi");
        assert!(common::audit_trails().await.is_empty());

        // The right tenant with an invalid body is an ordinary validation error.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .from("/employees/create")
            .form([("tenant", tenant_id("maju-jaya")), ("employee_number", "")])
            .await
            .assert_redirect_back_with_errors(&["employee_number"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_forbidden_person_gets_403_before_the_stale_tab_check(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        let target = employee("maju-jaya", "E-001", "Andi").await;

        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_forbidden();
        app.put(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_forbidden();
        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("sentosa")), ("reason", "Data ganda")])
            .await
            .assert_forbidden();
    })
    .await;
}

/// Without a trail a write must not happen: the audit table is taken away, so every write fails.
#[laravel::test(app = create)]
async fn a_write_whose_audit_event_fails_is_not_kept(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE, UPDATE, DELETE]).await;
        let target = employee_in("maju-jaya", "E-001", "Andi", "Keuangan", EmployeeStatus::Active).await;
        common::break_audit("maju-jaya", true);

        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-002", "Baru"))
            .await
            .assert_internal_server_error();
        assert_eq!(count_in("maju-jaya").await, 1);

        app.put(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form(with(form("maju-jaya", "E-001", "Diubah"), "department", "Produksi"))
            .await
            .assert_internal_server_error();
        let unchanged = Employee::find_or_fail(target.id).await.unwrap();
        assert_eq!(unchanged.full_name, "Andi");
        assert_eq!(unchanged.department.as_deref(), Some("Keuangan"));

        app.delete(format!("/employees/{}", target.id))
            .with_cookies_from(&budi.cookies)
            .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
            .await
            .assert_internal_server_error();
        assert!(Employee::find_or_fail(target.id).await.unwrap().deleted_at.is_none());

        // The number of the failed create is not left taken.
        common::break_audit("maju-jaya", false);
        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-002", "Baru"))
            .await
            .assert_redirect();
        assert_eq!(count_in("maju-jaya").await, 2);
    })
    .await;
}

#[laravel::test(app = create)]
async fn index_counts_employees_by_status(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[VIEW]).await;
        for (number, status) in [
            ("E-001", EmployeeStatus::Active),
            ("E-002", EmployeeStatus::Active),
            ("E-003", EmployeeStatus::Inactive),
            ("E-004", EmployeeStatus::Terminated),
        ] {
            employee_in("maju-jaya", number, "Andi Pratama", "Keuangan", status).await;
        }
        common::in_tenant("maju-jaya", async || {
            create!(Employee {
                tenant_id: local_tenant("maju-jaya").await.id,
                employee_number: "E-005",
                full_name: "Sudah Dihapus",
                deleted_at: laravel::now().timestamp(),
            })
            .await
            .unwrap();
        })
        .await;
        employee("sentosa", "S-001", "Orang Sentosa").await;

        // The cards and tabs speak of the whole tenant, whatever the list is filtered by.
        budi.get(&app, "/employees?status=inactive&q=tidak-ada")
            .await
            .assert_ok()
            .assert_inertia()
            .equals(
                "counts",
                json!({ "all": 4, "active": 2, "inactive": 1, "terminated": 1, "resigned": 0, "incoming": 0 }),
            );
    })
    .await;
}

async fn outbox() -> Vec<OutboxEvent> {
    OutboxEvent::query()
        .order_by(OutboxEvent::id.asc())
        .get()
        .await
        .unwrap()
}

#[laravel::test(app = create)]
async fn a_write_leaves_an_event_for_the_platform_in_the_same_database(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE]).await;

        let response = app
            .post("/employees")
            .header("x-correlation-id", "req-42")
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-001", "Andi"))
            .await;
        response.assert_redirect().assert_header("x-correlation-id", "req-42");

        let created = Employee::query().first().await.unwrap().unwrap();
        let events = outbox().await;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].name, "hrms.employee.created.v1");
        assert_eq!(events[0].subject, "E-001");
        assert_eq!(events[0].tenant_id, created.tenant_id);
        assert_eq!(events[0].tenant_public_id, tenant_id("maju-jaya"));
        assert_eq!(events[0].actor_sub.as_deref(), Some("sub-budi"));
        assert_eq!(events[0].correlation_id.as_deref(), Some("req-42"));
        assert_eq!(
            events[0].payload.0,
            json!({ "employee_id": created.id, "employee_number": "E-001", "fields": [] })
        );
        assert_eq!(events[0].published_at, None);
        assert!(!events[0].event_id.is_empty());
        for entry in common::audit_trails().await {
            assert_eq!(entry.correlation_id.as_deref(), Some("req-42"));
        }
    })
    .await;
}

/// What a caller sends ends up in logs and rows, so only a plain token is taken.
#[laravel::test(app = create)]
async fn a_request_without_a_usable_correlation_id_is_given_one(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE]).await;

        let long = "a".repeat(65);
        for (number, sent) in [("E-001", "two words"), ("E-002", long.as_str())] {
            let response = app
                .post("/employees")
                .header("x-correlation-id", sent)
                .with_cookies_from(&budi.cookies)
                .form(form("maju-jaya", number, "Andi"))
                .await;
            response.assert_redirect();
            let given = response.header("x-correlation-id").expect("an id").to_owned();

            assert_ne!(given, sent);
            assert_eq!(given.len(), 36);
            assert_eq!(
                outbox().await.last().unwrap().correlation_id.as_deref(),
                Some(given.as_str())
            );
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_write_whose_event_cannot_be_left_is_not_kept(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&budi, "maju-jaya", &[CREATE]).await;
        common::break_outbox("maju-jaya", true);

        app.post("/employees")
            .with_cookies_from(&budi.cookies)
            .form(form("maju-jaya", "E-001", "Andi"))
            .await
            .assert_internal_server_error();

        assert_eq!(count_in("maju-jaya").await, 0);
        assert!(common::audit_trails().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn two_saves_at_once_give_one_person_the_email(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;

    let (first, second) = common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant("maju-jaya").await;
        let actor = User::first_where(User::sub.eq(sari.sub)).await.unwrap().unwrap();
        let ports = crate::domains::employees::ports();
        let save = |number: &str| {
            let details = EmployeeDetails {
                employee_number: number.to_owned(),
                full_name: "Kembar".to_owned(),
                email: Some("kembar@maju.test".to_owned()),
                phone: None,
                birth_date: None,
                gender: None,
                department: None,
                position: None,
                hire_date: None,
                status: EmployeeStatus::Active,
                address: None,
            };
            let starting = Starting {
                reason: None,
                effective_date: None,
                employment: None,
            };

            create_employee::run(&ports, &tenant, &actor, details, starting)
        };

        tokio::join!(save("E-001"), save("E-002"))
    })
    .await;

    let refused = [first.unwrap(), second.unwrap()]
        .into_iter()
        .filter(|saved| matches!(saved, Err(Conflict::Email)))
        .count();
    assert_eq!(refused, 1);
    assert_eq!(count_in("maju-jaya").await, 1);
}
