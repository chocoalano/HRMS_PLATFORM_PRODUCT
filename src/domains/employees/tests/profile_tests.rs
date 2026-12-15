use crate::testing::fixtures as common;

use common::linking;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use common::{create, platform, sign_in, tenant_id};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::date;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

const SELF_VIEW: &str = permission::SELF_VIEW;
const SELF_UPDATE: &str = permission::SELF_UPDATE;

/// A signed-in person.
struct Person {
    cookies: TestResponse,
    sub: &'static str,
}

impl Person {
    fn get(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.get(uri.into()).with_cookies_from(&self.cookies)
    }

    fn put(&self, app: &Application, body: Vec<(String, String)>) -> TestRequest {
        app.put("/profile")
            .with_cookies_from(&self.cookies)
            .from("/profile")
            .form(body)
    }

    /// Opens the tenant on the platform picker and is seen there, so the default role is given.
    async fn work_in(&self, app: &Application, slug: &str) {
        app.post("/workspace")
            .with_cookies_from(&self.cookies)
            .form([("tenant", tenant_id(slug))])
            .await
            .assert_redirect();
        app.get("/dashboard").with_cookies_from(&self.cookies).await.assert_ok();
    }
}

async fn sign_in_as(app: &Application, platform: &FakePlatform, sub: &'static str, slug: &str) -> Person {
    let person = Person {
        cookies: sign_in(app, platform, sub).await,
        sub,
    };
    // Budi has one tenant, which is opened for him; Sari chooses.
    if sub == "sub-sari" {
        person.work_in(app, slug).await;
    } else {
        app.get("/dashboard")
            .with_cookies_from(&person.cookies)
            .await
            .assert_ok();
    }

    person
}

async fn local_tenant(slug: &str) -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(slug)),
        create!(Tenant { name: slug, .. }),
    )
    .await
    .unwrap()
}

async fn user(sub: &str) -> User {
    User::first_where(User::sub.eq(sub)).await.unwrap().unwrap()
}

/// Replaces what the person holds in the tenant with exactly these permissions.
async fn grant(person: &Person, slug: &str, permissions: &[&str]) {
    common::in_tenant(slug, async || {
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&user(person.sub).await, &local_tenant(slug).await, &[], &permissions)
            .await
            .unwrap();
    })
    .await
}

/// A complete employee of the tenant, linked to the person.
async fn employee_of(person: &Person, slug: &str, number: &str, name: &str) -> Employee {
    common::in_tenant(slug, async || {
        let mut employee = create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: name,
            email: format!("{number}@example.test").to_lowercase(),
            phone: "0811",
            birth_date: Some(date(1990, 5, 17)),
            gender: "female",
            department: "Keuangan",
            position: "Staf",
            hire_date: Some(date(2020, 1, 2)),
            address: "Jl. Lama 1",
        })
        .await
        .unwrap();
        linking::link(&mut employee, &user(person.sub).await).await.unwrap();

        employee
    })
    .await
}

/// A record nobody is linked to.
async fn unlinked(slug: &str, number: &str, name: &str) -> Employee {
    common::in_tenant(slug, async || {
        create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: name,
            phone: "0899",
            address: "Jl. Orang Lain 9",
        })
        .await
        .unwrap()
    })
    .await
}

async fn reload(employee: &Employee) -> Employee {
    common::in_tenant_of(employee.tenant_id, async || {
        Employee::find_or_fail(employee.id).await.unwrap()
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

fn body(slug: &str, fields: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once(("tenant", tenant_id(slug)))
        .chain(fields.iter().copied())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

/// What the page shows of the record `employee_of` makes.
fn shown(number: &str, name: &str) -> Value {
    json!({
        "employee_number": number,
        "full_name": name,
        "email": format!("{}@example.test", number.to_lowercase()),
        "phone": "0811",
        "birth_date": "1990-05-17",
        "gender": "female",
        "department": "Keuangan",
        "position": "Staf",
        "hire_date": "2020-01-02",
        "status": "active",
        "address": "Jl. Lama 1",
    })
}

#[laravel::test(app = create)]
async fn a_linked_person_sees_only_their_own_record(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;
        unlinked("maju-jaya", "E-002", "Orang Lain").await;
        assert_eq!(mine.user_id, Some(user("sub-budi").await.id));

        let page = budi.get(&app, "/profile").await;
        page.assert_ok()
            .assert_inertia()
            .component("profiles/Show")
            .equals("tenant", tenant_id("maju-jaya"))
            .equals("can_update", true)
            .equals("employee", shown("E-001", "Budi Santoso"));
        // Nothing of anyone else is anywhere in the page.
        let text = page.text();
        for secret in ["Orang Lain", "E-002", "Jl. Orang Lain 9", "0899"] {
            assert!(!text.contains(secret), "the page leaks `{secret}`");
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_record_is_shown_without_ids_or_internal_fields(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;

        let page = budi.get(&app, "/profile").await;
        let page = page.assert_inertia();
        for key in [
            "id",
            "tenant_id",
            "user_id",
            "deleted_at",
            "created_at",
            "updated_at",
            "user",
            "tenant",
        ] {
            page.missing(&format!("employee.{key}"));
        }
        page.has_count("employee", 11);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_unlinked_person_sees_the_not_linked_message(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        unlinked("maju-jaya", "E-002", "Orang Lain").await;

        let page = budi.get(&app, "/profile").await;
        page.assert_ok()
            .assert_inertia()
            .component("profiles/Show")
            .equals("employee", Value::Null)
            .equals("can_update", true)
            .equals("tenant", tenant_id("maju-jaya"));
        assert!(!page.text().contains("Orang Lain"));
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_deleted_record_is_not_shown(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mut mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;
        // A record deleted without being unlinked (linking frees the account on deletion, but the page
        // must not depend on that).
        laravel::model::update!(mine {
            deleted_at: laravel::now().timestamp()
        })
        .await
        .unwrap();

        budi.get(&app, "/profile")
            .await
            .assert_ok()
            .assert_inertia()
            .equals("employee", Value::Null);
        budi.put(&app, body("maju-jaya", &[("phone", "0812")]))
            .await
            .assert_not_found();
        assert_eq!(reload(&mine).await.phone.as_deref(), Some("0811"));
        assert!(events("profile.updated").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn view_requires_self_view(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;

        // Having only the update permission does not open the page.
        grant(&budi, "maju-jaya", &[SELF_UPDATE]).await;
        budi.get(&app, "/profile").await.assert_forbidden();
        grant(&budi, "maju-jaya", &[]).await;
        budi.get(&app, "/profile").await.assert_forbidden();

        grant(&budi, "maju-jaya", &[SELF_VIEW]).await;
        budi.get(&app, "/profile")
            .await
            .assert_ok()
            .assert_inertia()
            .equals("can_update", false)
            .equals("employee.employee_number", "E-001");

        // A guest goes to sign in.
        app.get("/profile").await.assert_redirect();
    })
    .await;
}

#[laravel::test(app = create)]
async fn update_requires_self_update(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;

        // Viewing is not enough, and nothing is written.
        grant(&budi, "maju-jaya", &[SELF_VIEW]).await;
        budi.put(&app, body("maju-jaya", &[("phone", "0812")]))
            .await
            .assert_forbidden();
        grant(&budi, "maju-jaya", &[]).await;
        budi.put(&app, body("maju-jaya", &[("phone", "0812")]))
            .await
            .assert_forbidden();
        assert_eq!(reload(&mine).await.phone.as_deref(), Some("0811"));
        assert!(common::audit_trails().await.is_empty());

        // Updating without viewing is enough to write.
        grant(&budi, "maju-jaya", &[SELF_UPDATE]).await;
        budi.put(&app, body("maju-jaya", &[("phone", "0812")]))
            .await
            .assert_redirect_to("/profile");
        assert_eq!(reload(&mine).await.phone.as_deref(), Some("0812"));
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_person_with_no_permission_in_this_tenant_is_refused_before_the_stale_tab_check(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;
        grant(&budi, "maju-jaya", &[SELF_VIEW]).await;

        // 403 wins over 409, with a valid and with an invalid body.
        budi.put(&app, body("sentosa", &[("phone", "0812")]))
            .await
            .assert_forbidden();
        budi.put(&app, body("sentosa", &[("phone", &"9".repeat(40))]))
            .await
            .assert_forbidden();
        assert_eq!(reload(&mine).await.phone.as_deref(), Some("0811"));
    })
    .await;
}

#[laravel::test(app = create)]
async fn update_changes_only_phone_and_address(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;
        let other_tenant = local_tenant("sentosa").await;
        let before = reload(&mine).await;

        budi.put(
            &app,
            body(
                "maju-jaya",
                &[
                    ("phone", "0812-3456"),
                    ("address", "Jl. Baru 2"),
                    ("status", "terminated"),
                    ("position", "Direktur"),
                    ("department", "Rahasia"),
                    ("employee_number", "E-999"),
                    ("user_id", "9999"),
                    ("tenant_id", &other_tenant.id.to_string()),
                    ("full_name", "Orang Lain"),
                    ("email", "lain@example.test"),
                    ("gender", "male"),
                    ("birth_date", "1980-01-01"),
                    ("hire_date", "2000-01-01"),
                    ("id", "1234"),
                    ("deleted_at", "2020-01-01 00:00:00"),
                ],
            ),
        )
        .await
        .assert_redirect_to("/profile")
        .assert_status(303);

        let after = reload(&mine).await;
        assert_eq!(after.phone.as_deref(), Some("0812-3456"));
        assert_eq!(after.address.as_deref(), Some("Jl. Baru 2"));
        assert_eq!(after.status, EmployeeStatus::Active);
        assert_eq!(after.position, before.position);
        assert_eq!(after.department, before.department);
        assert_eq!(after.employee_number, before.employee_number);
        assert_eq!(after.user_id, before.user_id);
        assert_eq!(after.tenant_id, before.tenant_id);
        assert_eq!(after.full_name, before.full_name);
        assert_eq!(after.email, before.email);
        assert_eq!(after.gender, before.gender);
        assert_eq!(after.birth_date, before.birth_date);
        assert_eq!(after.hire_date, before.hire_date);
        assert_eq!(after.id, before.id);
        assert!(after.deleted_at.is_none());

        // The page shows the new values.
        budi.get(&app, "/profile")
            .await
            .assert_inertia()
            .equals("employee.phone", "0812-3456")
            .equals("employee.address", "Jl. Baru 2")
            .equals("employee.status", "active");
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_successful_update_says_so_in_indonesian(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;

        budi.put(&app, body("maju-jaya", &[("phone", "0812")]))
            .follow_redirects()
            .await
            .assert_ok()
            .assert_inertia()
            .component("profiles/Show")
            .flash("toast", "Profil diperbarui.");
    })
    .await;
}

#[laravel::test(app = create)]
async fn phone_and_address_can_be_cleared_and_are_trimmed(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;

        budi.put(&app, body("maju-jaya", &[("phone", "  0813  "), ("address", "")]))
            .await
            .assert_redirect_to("/profile");
        let saved = reload(&mine).await;
        assert_eq!(saved.phone.as_deref(), Some("0813"));
        assert_eq!(saved.address, None);
        assert_eq!(
            events("profile.updated").await[0].meta.0,
            json!({ "fields": ["phone", "address"] })
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn invalid_input_is_refused_in_indonesian_and_writes_nothing(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;

        budi.put(
            &app,
            body(
                "maju-jaya",
                &[("phone", &"1".repeat(33)), ("address", &"a".repeat(501))],
            ),
        )
        .await
        .assert_redirect_back_with_errors(&["phone", "address"])
        .assert_invalid_messages(&[
            ("phone", "Telepon paling banyak 32 karakter."),
            ("address", "Alamat paling banyak 500 karakter."),
        ]);

        assert_eq!(reload(&mine).await.phone.as_deref(), Some("0811"));
        assert!(common::audit_trails().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_update_is_audited_with_field_names_only(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;
        let tenant = local_tenant("maju-jaya").await;
        let events_before = AuditEvent::query().get().await.unwrap().len();

        budi.put(
            &app,
            body("maju-jaya", &[("phone", "0812-3456"), ("address", "Jl. Lama 1")]),
        )
        .await
        .assert_redirect_to("/profile");

        let saved = events("profile.updated").await;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].tenant_id, tenant.id);
        assert_eq!(saved[0].actor_user_id, Some(user("sub-budi").await.id));
        assert_eq!(saved[0].subject.as_deref(), Some("E-001"));
        // Only what changed, and never the values.
        assert_eq!(saved[0].meta.0, json!({ "fields": ["phone"] }));
        assert_eq!(AuditEvent::query().get().await.unwrap().len(), events_before + 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_update_that_changes_nothing_writes_no_audit_event(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;
        let before = reload(&mine).await;

        budi.put(&app, body("maju-jaya", &[("phone", "0811"), ("address", "Jl. Lama 1")]))
            .await
            .assert_redirect_to("/profile");
        // Fields the person may not change count as nothing as well, and so does an empty body.
        budi.put(
            &app,
            body(
                "maju-jaya",
                &[("phone", "0811"), ("address", "Jl. Lama 1"), ("status", "inactive")],
            ),
        )
        .await
        .assert_redirect_to("/profile");

        assert!(events("profile.updated").await.is_empty());
        assert_eq!(reload(&mine).await.updated_at, before.updated_at);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_unlinked_person_cannot_update_anything(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let theirs = unlinked("maju-jaya", "E-002", "Orang Lain").await;

        // No record of their own: 404, whatever they try to point at.
        budi.put(&app, body("maju-jaya", &[("phone", "0812"), ("address", "Baru")]))
            .await
            .assert_not_found();
        budi.put(
            &app,
            body(
                "maju-jaya",
                &[
                    ("phone", "0812"),
                    ("employee_number", "E-002"),
                    ("id", &theirs.id.to_string()),
                    ("user_id", &user("sub-budi").await.id.to_string()),
                ],
            ),
        )
        .await
        .assert_not_found();

        let untouched = reload(&theirs).await;
        assert_eq!(untouched.phone.as_deref(), Some("0899"));
        assert_eq!(untouched.address.as_deref(), Some("Jl. Orang Lain 9"));
        assert_eq!(untouched.user_id, None);
        assert!(common::audit_trails().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_same_person_in_two_tenants_sees_and_changes_only_the_active_record(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = sign_in_as(&app, &platform, "sub-sari", "maju-jaya").await;
        let in_maju = employee_of(&sari, "maju-jaya", "E-001", "Sari di Maju Jaya").await;
        let in_sentosa = employee_of(&sari, "sentosa", "S-001", "Sari di Sentosa").await;
        // The person was first seen in Maju Jaya only; Sentosa gives its default role on first visit.
        sari.get(&app, "/profile")
            .await
            .assert_ok()
            .assert_inertia()
            .equals("tenant", tenant_id("maju-jaya"))
            .equals("employee.full_name", "Sari di Maju Jaya")
            .equals("employee.employee_number", "E-001");
        sari.put(&app, body("maju-jaya", &[("phone", "0811-MJ")]))
            .await
            .assert_redirect_to("/profile");
        assert_eq!(reload(&in_maju).await.phone.as_deref(), Some("0811-MJ"));
        assert_eq!(reload(&in_sentosa).await.phone.as_deref(), Some("0811"));

        sari.work_in(&app, "sentosa").await;
        let page = sari.get(&app, "/profile").await;
        page.assert_ok()
            .assert_inertia()
            .equals("tenant", tenant_id("sentosa"))
            .equals("employee.full_name", "Sari di Sentosa")
            .equals("employee.employee_number", "S-001")
            .equals("employee.phone", "0811");
        assert!(!page.text().contains("Sari di Maju Jaya"));

        // A form of the other tenant's tab is refused, and the right one changes only this record.
        sari.put(&app, body("maju-jaya", &[("phone", "stale")]))
            .await
            .assert_status(409);
        sari.put(&app, body("sentosa", &[("phone", "0811-SN")]))
            .await
            .assert_redirect_to("/profile");
        assert_eq!(reload(&in_sentosa).await.phone.as_deref(), Some("0811-SN"));
        assert_eq!(reload(&in_maju).await.phone.as_deref(), Some("0811-MJ"));

        let saved = events("profile.updated").await;
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[0].tenant_id, local_tenant("maju-jaya").await.id);
        assert_eq!(saved[1].tenant_id, local_tenant("sentosa").await.id);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_record_in_another_tenant_alone_is_not_shown(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = sign_in_as(&app, &platform, "sub-sari", "maju-jaya").await;
        let in_sentosa = employee_of(&sari, "sentosa", "S-001", "Sari di Sentosa").await;

        // Linked only in Sentosa, working in Maju Jaya: nothing is shown and nothing can be written.
        let page = sari.get(&app, "/profile").await;
        page.assert_ok().assert_inertia().equals("employee", Value::Null);
        assert!(!page.text().contains("Sari di Sentosa"));
        sari.put(&app, body("maju-jaya", &[("phone", "0812")]))
            .await
            .assert_not_found();
        assert_eq!(reload(&in_sentosa).await.phone.as_deref(), Some("0811"));
        assert!(common::audit_trails().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn two_people_of_one_tenant_cannot_see_or_change_each_other(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = sign_in_as(&app, &platform, "sub-sari", "maju-jaya").await;
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let hers = employee_of(&sari, "maju-jaya", "E-001", "Sari Wijaya").await;
        let his = employee_of(&budi, "maju-jaya", "E-002", "Budi Santoso").await;

        let page = budi.get(&app, "/profile").await;
        page.assert_inertia().equals("employee.employee_number", "E-002");
        assert!(!page.text().contains("Sari Wijaya"));
        let page = sari.get(&app, "/profile").await;
        page.assert_inertia().equals("employee.employee_number", "E-001");
        assert!(!page.text().contains("Budi Santoso"));

        // Pointing at the other's record changes nothing of hers.
        budi.put(
            &app,
            body(
                "maju-jaya",
                &[
                    ("phone", "0899-BUDI"),
                    ("id", &hers.id.to_string()),
                    ("employee_number", "E-001"),
                    ("user_id", &user("sub-sari").await.id.to_string()),
                ],
            ),
        )
        .await
        .assert_redirect_to("/profile");

        assert_eq!(reload(&hers).await.phone.as_deref(), Some("0811"));
        assert_eq!(reload(&hers).await.user_id, Some(user("sub-sari").await.id));
        assert_eq!(reload(&his).await.phone.as_deref(), Some("0899-BUDI"));
        assert_eq!(reload(&his).await.employee_number, "E-002");
        let saved = events("profile.updated").await;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].subject.as_deref(), Some("E-002"));
        assert_eq!(saved[0].actor_user_id, Some(user("sub-budi").await.id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_stale_tab_is_refused_even_when_its_fields_are_wrong(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;

        budi.put(&app, body("sentosa", &[("phone", "0812")]))
            .await
            .assert_status(409);
        budi.put(&app, body("sentosa", &[("phone", &"1".repeat(40))]))
            .await
            .assert_status(409);
        // No tenant at all counts as a stale tab.
        budi.put(&app, vec![("phone".to_owned(), "0812".to_owned())])
            .await
            .assert_status(409);
        assert_eq!(reload(&mine).await.phone.as_deref(), Some("0811"));
        assert!(common::audit_trails().await.is_empty());

        // The right tenant with an invalid body is an ordinary validation error.
        budi.put(&app, body("maju-jaya", &[("phone", &"1".repeat(40))]))
            .await
            .assert_redirect_back_with_errors(&["phone"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_unlinked_person_with_a_stale_tab_gets_409_not_404(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;

        budi.put(&app, body("sentosa", &[("phone", "0812")]))
            .await
            .assert_status(409);
    })
    .await;
}

/// Without a trail a write must not happen: the audit table is taken away, so the write fails.
#[laravel::test(app = create)]
async fn a_change_whose_audit_event_fails_is_not_kept(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in_as(&app, &platform, "sub-budi", "maju-jaya").await;
        let mine = employee_of(&budi, "maju-jaya", "E-001", "Budi Santoso").await;
        common::break_audit("maju-jaya", true);

        budi.put(&app, body("maju-jaya", &[("phone", "0812"), ("address", "Baru")]))
            .await
            .assert_internal_server_error();

        let unchanged = reload(&mine).await;
        assert_eq!(unchanged.phone.as_deref(), Some("0811"));
        assert_eq!(unchanged.address.as_deref(), Some("Jl. Lama 1"));
    })
    .await;
}
