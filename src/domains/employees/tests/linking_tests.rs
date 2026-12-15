use crate::testing::fixtures as common;

use common::linking;

use crate::domains::employees::EmployeeStatus;
use crate::domains::employees::records::Employee;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantUser;
use common::{create, platform, sign_in, sso_tenant, tenant_id};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;
use sso_sas::{Account, Identity};

const VIEW: &str = permission::EMPLOYEES_VIEW;
const CREATE: &str = permission::EMPLOYEES_CREATE;
const UPDATE: &str = permission::EMPLOYEES_UPDATE;
const DELETE: &str = permission::EMPLOYEES_DELETE;

const UNAVAILABLE: &str = "Akun yang dipilih tidak tersedia untuk ditautkan.";
const ALREADY_LINKED: &str = "Karyawan ini sudah tertaut ke akun. Lepas akun lebih dulu.";

/// A signed-in person who works in one tenant.
struct Person {
    cookies: TestResponse,
    sub: &'static str,
}

impl Person {
    fn get(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.get(uri.into()).with_cookies_from(&self.cookies)
    }

    fn put_account(&self, app: &Application, employee: u64, body: Vec<(String, String)>) -> TestRequest {
        app.put(format!("/employees/{employee}/account"))
            .with_cookies_from(&self.cookies)
            .from(&format!("/employees/{employee}"))
            .form(body)
    }

    fn delete_account(&self, app: &Application, employee: u64, tenant: &str) -> TestRequest {
        app.delete(format!("/employees/{employee}/account"))
            .with_cookies_from(&self.cookies)
            .from(&format!("/employees/{employee}"))
            .form([("tenant", tenant)])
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

/// An employee as HR stores it: the email is trimmed and lowercase.
async fn employee(slug: &str, number: &str, email: Option<&str>) -> Employee {
    common::in_tenant(slug, async || {
        create!(Employee {
            tenant_id: local_tenant(slug).await.id,
            employee_number: number,
            full_name: format!("Karyawan {number}"),
            email: email,
        })
        .await
        .unwrap()
    })
    .await
}

async fn terminated(mut employee: Employee) -> Employee {
    update!(employee {
        status: EmployeeStatus::Terminated
    })
    .await
    .unwrap();

    employee
}

async fn reload(employee: &Employee) -> Employee {
    common::in_tenant_of(employee.tenant_id, async || {
        Employee::find_or_fail(employee.id).await.unwrap()
    })
    .await
}

async fn linked_user(employee: &Employee) -> Option<u64> {
    reload(employee).await.user_id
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

fn identity(sub: &str, email: &str, verified: bool, tenants: &[&str]) -> Identity {
    Identity {
        sub: sub.to_owned(),
        name: Some("Seseorang".to_owned()),
        email: Some(email.to_owned()),
        email_verified: verified,
        tenants: tenants.iter().map(|slug| sso_tenant(slug, "user")).collect(),
    }
}

/// A complete, valid employee form. `tenant` is the platform tenant the form was opened for.
fn form(slug: &str, number: &str) -> Vec<(String, String)> {
    [
        ("tenant", tenant_id(slug)),
        ("employee_number", number),
        ("full_name", "Karyawan Baru"),
        ("reason", "Perbaikan data"),
        ("status", "active"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .chain([("email".to_owned(), format!("{}@{slug}.test", number.to_lowercase()))])
    .collect()
}

fn with(mut form: Vec<(String, String)>, key: &str, value: &str) -> Vec<(String, String)> {
    form.retain(|(name, _)| name != key);
    form.push((key.to_owned(), value.to_owned()));

    form
}

fn account_body(slug: &str, user_id: u64) -> Vec<(String, String)> {
    vec![
        ("tenant".to_owned(), tenant_id(slug).to_owned()),
        ("user_id".to_owned(), user_id.to_string()),
    ]
}

/// Budi and Sari as the platform knows them, plus Dewi, who belongs to Sentosa only.
fn platform_with_dewi() -> FakePlatform {
    let platform = platform();
    platform
        .person("sub-dewi", "Dewi Lestari", "dewi@example.test")
        .grant("sub-dewi", vec![sso_tenant("sentosa", "user")]);

    platform
}

#[laravel::test(app = create)]
async fn signing_in_links_a_matching_employee(app: Application) {
    common::in_tenant("maju-jaya", async || {
        // The platform spells the email in capitals; HR stored it lowercase.
        let platform = platform();
        platform
            .person("sub-budi", "Budi Santoso", "Budi.Santoso@EXAMPLE.test")
            .grant("sub-budi", vec![sso_tenant("maju-jaya", "user")]);
        let _fake = platform.serve();
        let tenant = local_tenant("maju-jaya").await;
        let target = employee("maju-jaya", "E-001", Some("budi.santoso@example.test")).await;
        let other = employee("maju-jaya", "E-002", Some("siti@example.test")).await;
        let no_email = employee("maju-jaya", "E-003", None).await;

        sign_in(&app, &platform, "sub-budi").await;

        let budi = user("sub-budi").await;
        assert_eq!(linked_user(&target).await, Some(budi.id));
        assert_eq!(linked_user(&other).await, None);
        assert_eq!(linked_user(&no_email).await, None);

        let linked = events("employee.account_linked").await;
        assert_eq!(linked.len(), 1);
        assert_eq!(linked[0].tenant_id, tenant.id);
        assert_eq!(linked[0].actor_user_id, None);
        assert_eq!(linked[0].subject.as_deref(), Some("E-001"));
        assert_eq!(linked[0].meta.0, json!({ "user_id": budi.id }));
    })
    .await;
}

#[laravel::test(app = create)]
async fn signing_in_skips_a_terminated_record_with_the_same_email(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        // The company address of someone who left was given to a new hire; the leaver's record is older.
        let leaver = terminated(employee("maju-jaya", "E-001", Some("budi@example.test")).await).await;
        let hire = employee("maju-jaya", "E-002", Some("budi@example.test")).await;
        assert!(leaver.id < hire.id);

        sign_in(&app, &platform, "sub-budi").await;

        let budi = user("sub-budi").await;
        assert_eq!(linked_user(&leaver).await, None);
        assert_eq!(linked_user(&hire).await, Some(budi.id));
        let linked = events("employee.account_linked").await;
        assert_eq!(linked.len(), 1);
        assert_eq!(linked[0].subject.as_deref(), Some("E-002"));
    })
    .await;
}

#[laravel::test(app = create)]
async fn signing_in_never_links_a_terminated_record(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let tenant = local_tenant("maju-jaya").await;
        let leaver = terminated(employee("maju-jaya", "E-001", Some("budi@example.test")).await).await;

        sign_in(&app, &platform, "sub-budi").await;

        let budi = user("sub-budi").await;
        assert_eq!(linked_user(&leaver).await, None);
        assert_eq!(linking::link_by_email(&budi, &[tenant.id]).await.unwrap(), 0);
        assert_eq!(linked_user(&leaver).await, None);
        assert!(events("employee.account_linked").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_new_terminated_employee_is_not_linked_to_a_member(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[CREATE]).await;

        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(with(
                with(form("maju-jaya", "E-001"), "email", "budi@example.test"),
                "status",
                "terminated",
            ))
            .await
            .assert_redirect();

        let created = Employee::first_where(Employee::employee_number.eq("E-001"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(created.status, EmployeeStatus::Terminated);
        assert_eq!(created.user_id, None);
        assert!(events("employee.account_linked").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_unverified_email_does_not_link(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let _ = app;
        let target = employee("maju-jaya", "E-001", Some("budi@example.test")).await;

        let unverified = identity("sub-budi", "Budi@Example.Test", false, &["maju-jaya"]);
        let budi = User::sync(&unverified).await.unwrap();
        assert!(!budi.email_verified);
        assert_eq!(linked_user(&target).await, None);
        assert_eq!(linking::link_by_email(&budi, &[target.tenant_id]).await.unwrap(), 0);
        assert_eq!(linked_user(&target).await, None);
        assert!(events("employee.account_linked").await.is_empty());

        // The same person once the platform has verified the address.
        let verified = identity("sub-budi", "Budi@Example.Test", true, &["maju-jaya"]);
        let budi = User::sync(&verified).await.unwrap();
        assert_eq!(linked_user(&target).await, Some(budi.id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_deleted_account_and_a_deleted_employee_are_never_linked(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let _ = app;
        let tenant = local_tenant("maju-jaya").await;
        let target = employee("maju-jaya", "E-001", Some("budi@example.test")).await;

        // An anonymised account, even one made to look verified with the address of the employee.
        let gone = create!(User {
            sub: "sub-gone",
            name: "Akun dihapus",
            email: "budi@example.test",
            email_verified: true,
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
        assert_eq!(linking::link_by_email(&gone, &[tenant.id]).await.unwrap(), 0);
        assert_eq!(linked_user(&target).await, None);
        create!(TenantUser {
            tenant_id: tenant.id,
            user_id: gone.id
        })
        .await
        .unwrap();
        let mut again = employee("maju-jaya", "E-002", Some("budi@example.test")).await;
        linking::link_new(&mut again).await.unwrap();
        assert_eq!(again.user_id, None);
        assert_eq!(linked_user(&again).await, None);

        // A later sync leaves the anonymised row alone, so nothing links through it either.
        let mut late = identity("sub-gone", "budi@example.test", true, &["maju-jaya"]);
        late.name = Some("Budi".into());
        let still = User::sync(&late).await.unwrap();
        assert_eq!(still.id, gone.id);
        assert_eq!(linked_user(&target).await, None);

        // A deleted employee is not linked by email either.
        let mut deleted = employee("maju-jaya", "E-003", Some("sari@example.test")).await;
        update!(deleted {
            deleted_at: laravel::now().timestamp()
        })
        .await
        .unwrap();
        let sari = User::sync(&identity("sub-sari", "sari@example.test", true, &["maju-jaya"]))
            .await
            .unwrap();
        assert_eq!(linked_user(&deleted).await, None);
        assert_eq!(linking::link_by_email(&sari, &[tenant.id]).await.unwrap(), 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_new_employee_links_to_an_existing_user(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[CREATE, UPDATE, VIEW]).await;
        let budi = user("sub-budi").await;

        // The email is stored lowercase and trimmed, and matches the account in any case.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(with(form("maju-jaya", "E-001"), "email", "  BUDI@Example.Test "))
            .await
            .assert_redirect();
        let created = Employee::first_where(Employee::employee_number.eq("E-001"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(created.email.as_deref(), Some("budi@example.test"));
        assert_eq!(created.user_id, Some(budi.id));

        let linked = events("employee.account_linked").await;
        assert_eq!(linked.len(), 1);
        assert_eq!(linked[0].subject.as_deref(), Some("E-001"));
        assert_eq!(linked[0].meta.0, json!({ "user_id": budi.id }));
        assert_eq!(events("employee.created").await.len(), 1);

        // An email nobody has gives no link.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(with(form("maju-jaya", "E-002"), "email", "tidak.ada@example.test"))
            .await
            .assert_redirect();
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(form("maju-jaya", "E-003"))
            .await
            .assert_redirect();
        let others = Employee::query()
            .filter(Employee::employee_number.is_in(["E-002", "E-003"]))
            .get()
            .await
            .unwrap();
        assert_eq!(others.len(), 2);
        assert!(others.iter().all(|employee| employee.user_id.is_none()));
    })
    .await;
}

#[laravel::test(app = create)]
async fn setting_an_email_on_update_links_but_never_moves_a_link(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let (budi, sari_user) = (user("sub-budi").await, user("sub-sari").await);
        let target = employee("maju-jaya", "E-001", None).await;
        let put = |email: &'static str| {
            app.put(format!("/employees/{}", target.id))
                .with_cookies_from(&sari.cookies)
                .form(with(form("maju-jaya", "E-001"), "email", email))
        };

        put("budi@example.test").await.assert_redirect();
        assert_eq!(linked_user(&target).await, Some(budi.id));
        assert_eq!(events("employee.account_linked").await.len(), 1);

        // Another address, even Sari's own, leaves the employee with the account it has.
        put("sari@example.test").await.assert_redirect();
        let after = reload(&target).await;
        assert_eq!(after.email.as_deref(), Some("sari@example.test"));
        assert_eq!(after.user_id, Some(budi.id));
        assert_ne!(after.user_id, Some(sari_user.id));
        assert_eq!(events("employee.account_linked").await.len(), 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_new_employee_is_not_linked_to_an_unverified_account(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[CREATE]).await;
        update!(User::query().filter(User::sub.eq("sub-budi")) { email_verified: false })
            .await
            .unwrap();

        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(with(form("maju-jaya", "E-001"), "email", "budi@example.test"))
            .await
            .assert_redirect();
        let created = Employee::first_where(Employee::employee_number.eq("E-001"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(created.user_id, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_already_linked_employee_is_not_moved_by_another_user(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        let tenant = local_tenant("maju-jaya").await;
        let sari_user = user(sari.sub).await;
        // HR linked this record to Sari by hand, though it carries Budi's address.
        let mut target = employee("maju-jaya", "E-001", Some("budi@example.test")).await;
        linking::link(&mut target, &sari_user).await.unwrap();
        assert_eq!(target.user_id, Some(sari_user.id));

        sign_in(&app, &platform, "sub-budi").await;
        let budi = user("sub-budi").await;
        assert_eq!(linked_user(&target).await, Some(sari_user.id));
        assert_eq!(linking::link_by_email(&budi, &[tenant.id]).await.unwrap(), 0);
        assert_eq!(linked_user(&target).await, Some(sari_user.id));

        // Nor by the other entry points.
        linking::link_new(&mut target).await.unwrap();
        assert_eq!(target.user_id, Some(sari_user.id));
        assert!(!linking::link(&mut target, &budi).await.unwrap());
        assert_eq!(linked_user(&target).await, Some(sari_user.id));
        assert_eq!(events("employee.account_linked").await.len(), 0);
    })
    .await;
}

#[laravel::test(app = create)]
async fn two_employees_with_the_same_email_link_only_the_first(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let _ = app;
        let tenant = local_tenant("maju-jaya").await;
        let first = employee("maju-jaya", "E-001", Some("budi@example.test")).await;
        let second = employee("maju-jaya", "E-002", Some("budi@example.test")).await;
        let third = employee("maju-jaya", "E-003", Some("budi@example.test")).await;
        assert!(first.id < second.id && second.id < third.id);

        let budi = User::sync(&identity("sub-budi", "budi@example.test", true, &["maju-jaya"]))
            .await
            .unwrap();
        assert_eq!(linked_user(&first).await, Some(budi.id));
        assert_eq!(linked_user(&second).await, None);
        assert_eq!(linked_user(&third).await, None);

        // Signing in again links nothing more: the account has its employee in the tenant.
        assert_eq!(linking::link_by_email(&budi, &[tenant.id]).await.unwrap(), 0);
        assert_eq!(linked_user(&second).await, None);

        // Even a duplicate written straight to the table is refused by the database.
        let clash = update!(Employee::query().filter(Employee::id.eq(second.id)) { user_id: Some(budi.id) }).await;
        assert!(laravel::db::is_unique_violation(&clash.unwrap_err()));
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_lowest_id_is_linked_whatever_its_number(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let _ = app;
        let tenant = local_tenant("maju-jaya").await;
        // E-009 was created first, so it has the lowest id although its number sorts last.
        let first = employee("maju-jaya", "E-009", Some("budi@example.test")).await;
        let second = employee("maju-jaya", "E-001", Some("budi@example.test")).await;

        let budi = User::sync(&identity("sub-budi", "budi@example.test", true, &[]))
            .await
            .unwrap();
        assert_eq!(linking::link_by_email(&budi, &[tenant.id]).await.unwrap(), 1);
        assert_eq!(linked_user(&first).await, Some(budi.id));
        assert_eq!(linked_user(&second).await, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn linking_never_crosses_tenants(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform_with_dewi();
        let _fake = platform.serve();
        let sentosa = local_tenant("sentosa").await;
        let maju = local_tenant("maju-jaya").await;
        // Budi belongs to Maju Jaya only; Sari to both; Dewi to Sentosa only.
        let budi_in_sentosa = employee("sentosa", "S-001", Some("budi@example.test")).await;
        let budi_in_maju = employee("maju-jaya", "M-001", Some("budi@example.test")).await;
        let sari_in_sentosa = employee("sentosa", "S-002", Some("sari@example.test")).await;
        let sari_in_maju = employee("maju-jaya", "M-002", Some("sari@example.test")).await;
        let dewi_in_maju = employee("maju-jaya", "M-003", Some("dewi@example.test")).await;

        sign_in(&app, &platform, "sub-budi").await;
        sign_in(&app, &platform, "sub-sari").await;
        sign_in(&app, &platform, "sub-dewi").await;
        let (budi, sari, dewi) = (user("sub-budi").await, user("sub-sari").await, user("sub-dewi").await);

        assert_eq!(linked_user(&budi_in_sentosa).await, None);
        assert_eq!(linked_user(&budi_in_maju).await, Some(budi.id));
        assert_eq!(linked_user(&sari_in_sentosa).await, Some(sari.id));
        assert_eq!(linked_user(&sari_in_maju).await, Some(sari.id));
        assert_eq!(linked_user(&dewi_in_maju).await, None);

        // The same holds when the platform grants the account no tenant at all.
        let nobody = User::sync(&identity("sub-dewi", "dewi@example.test", true, &[]))
            .await
            .unwrap();
        assert_eq!(nobody.id, dewi.id);
        assert_eq!(linked_user(&dewi_in_maju).await, None);

        // And a tenant the account holds that has no row here yet is skipped, not an error.
        let kencana = identity("sub-dewi", "dewi@example.test", true, &["kencana"]);
        User::sync(&kencana).await.unwrap();
        assert_eq!(linked_user(&dewi_in_maju).await, None);
        let _ = (sentosa, maju);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_new_employee_is_never_linked_to_someone_of_another_tenant(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform_with_dewi();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "sentosa").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        work_in(&app, &platform, "sub-dewi", "sentosa").await;
        grant(&sari, "sentosa", &[CREATE, UPDATE]).await;
        let (budi, dewi) = (user("sub-budi").await, user("sub-dewi").await);

        // Budi's address in Sentosa, where he has no access: no link, however the record arrives.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(with(form("sentosa", "S-001"), "email", "budi@example.test"))
            .await
            .assert_redirect();
        let theirs = common::in_tenant("sentosa", async || {
            Employee::first_where(Employee::employee_number.eq("S-001"))
                .await
                .unwrap()
                .unwrap()
        })
        .await;
        assert_eq!(theirs.user_id, None);

        let mut direct = employee("sentosa", "S-002", Some("budi@example.test")).await;
        common::in_tenant("sentosa", async || linking::link_new(&mut direct).await.unwrap()).await;
        assert_eq!(direct.user_id, None);
        assert_eq!(linked_user(&direct).await, None);

        // Dewi does belong to Sentosa.
        app.post("/employees")
            .with_cookies_from(&sari.cookies)
            .form(with(form("sentosa", "S-003"), "email", "dewi@example.test"))
            .await
            .assert_redirect();
        let hers = common::in_tenant("sentosa", async || {
            Employee::first_where(Employee::employee_number.eq("S-003"))
                .await
                .unwrap()
                .unwrap()
        })
        .await;
        assert_eq!(hers.user_id, Some(dewi.id));
        assert_ne!(hers.user_id, Some(budi.id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn manual_link_requires_a_person_of_the_same_tenant(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform_with_dewi();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        work_in(&app, &platform, "sub-dewi", "sentosa").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let (budi, dewi) = (user("sub-budi").await, user("sub-dewi").await);
        let target = employee("maju-jaya", "E-001", None).await;
        let gone = create!(User {
            sub: "sub-gone",
            name: "Akun dihapus",
            email: "deleted-9@deleted.invalid",
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
        create!(TenantUser {
            tenant_id: target.tenant_id,
            user_id: gone.id
        })
        .await
        .unwrap();

        // Someone of another tenant, someone deleted, someone who does not exist, and a mistyped id all
        // give the same answer, so the form cannot be used to find out who exists elsewhere.
        for id in [dewi.id, gone.id, 987_654] {
            sari.put_account(&app, target.id, account_body("maju-jaya", id))
                .await
                .assert_redirect_back_with_errors(&["user_id"])
                .assert_invalid_messages(&[("user_id", UNAVAILABLE)]);
        }
        sari.put_account(
            &app,
            target.id,
            vec![
                ("tenant".into(), tenant_id("maju-jaya").into()),
                ("user_id".into(), "bukan-angka".into()),
            ],
        )
        .await
        .assert_redirect_back_with_errors(&["user_id"]);
        sari.put_account(&app, target.id, vec![("tenant".into(), tenant_id("maju-jaya").into())])
            .await
            .assert_redirect_back_with_errors(&["user_id"]);
        assert_eq!(linked_user(&target).await, None);
        assert!(events("employee.account_linked").await.is_empty());

        // One of the tenant is linked, and the answer is a redirect with 303.
        sari.put_account(&app, target.id, account_body("maju-jaya", budi.id))
            .await
            .assert_status(303)
            .assert_redirect_to(format!("/employees/{}", target.id));
        assert_eq!(linked_user(&target).await, Some(budi.id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn one_account_holds_one_employee_of_a_tenant_and_a_record_one_account(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let (budi, sari_user) = (user("sub-budi").await, user("sub-sari").await);
        let first = employee("maju-jaya", "E-001", None).await;
        let second = employee("maju-jaya", "E-002", None).await;
        // In Sentosa Budi has no record, and a person with records in two tenants is fine.
        let elsewhere = employee("sentosa", "S-001", None).await;

        sari.put_account(&app, first.id, account_body("maju-jaya", budi.id))
            .await
            .assert_status(303);

        // The account is taken in this tenant: the form refuses it, the table would too.
        sari.put_account(&app, second.id, account_body("maju-jaya", budi.id))
            .await
            .assert_redirect_back_with_errors(&["user_id"])
            .assert_invalid_messages(&[("user_id", UNAVAILABLE)]);
        assert_eq!(linked_user(&second).await, None);

        // A record that has an account is not given another one by the form.
        sari.put_account(&app, first.id, account_body("maju-jaya", sari_user.id))
            .await
            .assert_redirect_back_with_errors(&["user_id"])
            .assert_invalid_messages(&[("user_id", ALREADY_LINKED)]);
        assert_eq!(linked_user(&first).await, Some(budi.id));

        // Linking the same account again is not a second link either.
        sari.put_account(&app, first.id, account_body("maju-jaya", budi.id))
            .await
            .assert_redirect_back_with_errors(&["user_id"]);

        // The same person may hold a record in each tenant.
        let mut other_tenant = reload(&elsewhere).await;
        common::in_tenant("sentosa", async || {
            linking::link(&mut other_tenant, &budi).await.unwrap()
        })
        .await;
        assert_eq!(linked_user(&elsewhere).await, Some(budi.id));
        assert_eq!(events("employee.account_linked").await.len(), 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn manual_unlink_and_link_are_audited(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let (budi, sari_user) = (user("sub-budi").await, user("sub-sari").await);
        let tenant = local_tenant("maju-jaya").await;
        let target = employee("maju-jaya", "E-001", Some("budi@example.test")).await;

        sari.put_account(&app, target.id, account_body("maju-jaya", budi.id))
            .await
            .assert_status(303);
        sari.delete_account(&app, target.id, tenant_id("maju-jaya"))
            .await
            .assert_status(303)
            .assert_redirect_to(format!("/employees/{}", target.id));
        assert_eq!(linked_user(&target).await, None);

        // Removing a link that is not there changes nothing and records nothing.
        sari.delete_account(&app, target.id, tenant_id("maju-jaya"))
            .await
            .assert_status(303);

        // The account is free again, for the same record or another.
        sari.put_account(&app, target.id, account_body("maju-jaya", budi.id))
            .await
            .assert_status(303);
        assert_eq!(linked_user(&target).await, Some(budi.id));

        let linked = events("employee.account_linked").await;
        assert_eq!(linked.len(), 2);
        for event in &linked {
            assert_eq!(event.tenant_id, tenant.id);
            assert_eq!(event.actor_user_id, Some(sari_user.id));
            assert_eq!(event.subject.as_deref(), Some("E-001"));
            // Ids only: no name and no email.
            assert_eq!(event.meta.0, json!({ "user_id": budi.id }));
        }
        let unlinked = events("employee.account_unlinked").await;
        assert_eq!(unlinked.len(), 1);
        assert_eq!(unlinked[0].actor_user_id, Some(sari_user.id));
        assert_eq!(unlinked[0].subject.as_deref(), Some("E-001"));
        assert_eq!(unlinked[0].meta.0, json!({ "user_id": budi.id }));
    })
    .await;
}

/// Two people of the tenant with an account each, for the direct tests of `link` and `unlink`.
async fn two_accounts() -> (User, User) {
    let account = |sub: &'static str, email: &'static str| async move {
        create!(User {
            sub: sub,
            name: sub,
            email: email,
            email_verified: true,
        })
        .await
        .unwrap()
    };

    (
        account("sub-budi", "budi@example.test").await,
        account("sub-sari", "sari@example.test").await,
    )
}

#[laravel::test(app = create)]
async fn linking_a_record_someone_linked_meanwhile_changes_nothing(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let _ = app;
        let (budi, sari) = two_accounts().await;
        // Read while it had no account, then linked to Sari by someone else.
        let mut stale = employee("maju-jaya", "E-001", None).await;
        let mut fresh = reload(&stale).await;
        assert!(linking::link(&mut fresh, &sari).await.unwrap());

        assert!(!linking::link(&mut stale, &budi).await.unwrap());
        assert_eq!(stale.user_id, None);
        assert_eq!(linked_user(&stale).await, Some(sari.id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn unlinking_a_record_whose_link_changed_meanwhile_leaves_the_new_link(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let _ = app;
        let (budi, sari) = two_accounts().await;
        let mut record = employee("maju-jaya", "E-001", None).await;
        assert!(linking::link(&mut record, &budi).await.unwrap());
        // Read while linked to Budi; since then someone took Budi off and linked Sari.
        let mut stale = reload(&record).await;
        assert!(linking::unlink(&mut record).await.unwrap());
        assert!(linking::link(&mut record, &sari).await.unwrap());

        assert!(!linking::unlink(&mut stale).await.unwrap());
        assert_eq!(linked_user(&record).await, Some(sari.id));

        // Nor is a record whose link is already gone changed again.
        let mut gone = reload(&record).await;
        assert!(linking::unlink(&mut record).await.unwrap());
        assert_eq!(record.user_id, None);
        assert!(!linking::unlink(&mut gone).await.unwrap());
        assert_eq!(linked_user(&record).await, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn unlinking_reads_the_tenant_from_a_json_body_as_inertia_sends_it(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let budi = user("sub-budi").await;
        let mut target = employee("maju-jaya", "E-001", None).await;
        linking::link(&mut target, &budi).await.unwrap();
        let inertia_delete = |tenant: &str| {
            app.delete(format!("/employees/{}/account", target.id))
                .with_cookies_from(&sari.cookies)
                .from(&format!("/employees/{}", target.id))
                .header("x-inertia", "true")
                .header("content-type", "application/json")
                .body(json!({ "tenant": tenant }).to_string())
        };

        inertia_delete(tenant_id("sentosa")).await.assert_status(409);
        assert_eq!(linked_user(&target).await, Some(budi.id));

        inertia_delete(tenant_id("maju-jaya"))
            .await
            .assert_status(303)
            .assert_redirect_to(format!("/employees/{}", target.id));
        assert_eq!(linked_user(&target).await, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_account_routes_need_update_permission_before_anything_else(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        let target = employee("maju-jaya", "E-001", None).await;
        let linked = employee("maju-jaya", "E-002", None).await;
        let mut linked_row = reload(&linked).await;
        linking::link(&mut linked_row, &user("sub-budi").await).await.unwrap();

        for permissions in [&[][..], &[VIEW, CREATE, DELETE][..]] {
            grant(&budi, "maju-jaya", permissions).await;
            // A stale tab or an invalid body does not change a refusal into anything else.
            budi.put_account(&app, target.id, account_body("sentosa", 1))
                .await
                .assert_forbidden();
            budi.put_account(&app, target.id, vec![]).await.assert_forbidden();
            budi.put_account(&app, target.id, account_body("maju-jaya", 1))
                .await
                .assert_forbidden();
            budi.delete_account(&app, linked.id, tenant_id("sentosa"))
                .await
                .assert_forbidden();
            budi.delete_account(&app, linked.id, tenant_id("maju-jaya"))
                .await
                .assert_forbidden();
        }
        assert_eq!(linked_user(&linked).await, Some(user("sub-budi").await.id));
        assert!(events("employee.account_unlinked").await.is_empty());

        // With the permission it works.
        grant(&budi, "maju-jaya", &[UPDATE]).await;
        budi.delete_account(&app, linked.id, tenant_id("maju-jaya"))
            .await
            .assert_status(303);
        assert_eq!(linked_user(&linked).await, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_stale_tab_is_refused_on_the_account_routes(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let budi = user("sub-budi").await;
        let target = employee("maju-jaya", "E-001", None).await;
        let mut taken = employee("maju-jaya", "E-002", None).await;
        linking::link(&mut taken, &budi).await.unwrap();

        // The page was opened for Sentosa; the active tenant is Maju Jaya. Whatever the body holds, 409.
        for body in [
            account_body("sentosa", budi.id),
            account_body("sentosa", 987_654),
            vec![("tenant".to_owned(), "bukan-uuid".to_owned())],
            vec![("user_id".to_owned(), budi.id.to_string())],
            vec![],
        ] {
            sari.put_account(&app, target.id, body).await.assert_status(409);
        }
        // An id that does not exist is refused as stale first, not as missing.
        sari.put_account(&app, 987_654, account_body("sentosa", budi.id))
            .await
            .assert_status(409);
        for tenant in [tenant_id("sentosa"), "", "bukan-uuid"] {
            sari.delete_account(&app, taken.id, tenant).await.assert_status(409);
        }
        app.delete(format!("/employees/{}/account", taken.id))
            .with_cookies_from(&sari.cookies)
            .await
            .assert_status(409);

        assert_eq!(linked_user(&target).await, None);
        assert_eq!(linked_user(&taken).await, Some(budi.id));
        assert!(events("employee.account_linked").await.is_empty());
        assert!(events("employee.account_unlinked").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_employee_of_another_tenant_or_a_deleted_one_is_not_found(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform_with_dewi();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        // Sari may also update in Sentosa, but the tenant in use is Maju Jaya.
        grant(&sari, "sentosa", &[UPDATE]).await;
        let budi = user("sub-budi").await;
        // Each database numbers its own rows. The filler keeps the ids asked for below ones that only
        // the other tenant holds.
        employee("sentosa", "S-000", None).await;
        let theirs = employee("sentosa", "S-001", None).await;
        let mut linked_theirs = employee("sentosa", "S-002", None).await;
        let mut dewi_row = employee("sentosa", "S-003", None).await;
        let dewi = {
            work_in(&app, &platform, "sub-dewi", "sentosa").await;
            user("sub-dewi").await
        };
        common::in_tenant("sentosa", async || {
            linking::link(&mut linked_theirs, &dewi).await.unwrap();
            linking::link(&mut dewi_row, &budi).await.unwrap();
        })
        .await;
        let mut deleted = employee("maju-jaya", "E-001", None).await;
        update!(deleted {
            deleted_at: laravel::now().timestamp()
        })
        .await
        .unwrap();

        assert!(theirs.id > deleted.id);
        sari.put_account(&app, theirs.id, account_body("maju-jaya", budi.id))
            .await
            .assert_not_found();
        sari.delete_account(&app, linked_theirs.id, tenant_id("maju-jaya"))
            .await
            .assert_not_found();
        sari.put_account(&app, deleted.id, account_body("maju-jaya", budi.id))
            .await
            .assert_not_found();
        sari.delete_account(&app, deleted.id, tenant_id("maju-jaya"))
            .await
            .assert_not_found();
        sari.put_account(&app, 987_654, account_body("maju-jaya", budi.id))
            .await
            .assert_not_found();

        assert_eq!(linked_user(&theirs).await, None);
        assert_eq!(linked_user(&linked_theirs).await, Some(dewi.id));
        assert_eq!(linked_user(&deleted).await, None);
        assert!(events("employee.account_unlinked").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_link_change_whose_audit_event_fails_is_not_kept(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let budi = user("sub-budi").await;
        let free = employee("maju-jaya", "E-001", None).await;
        let mut held = employee("maju-jaya", "E-002", None).await;
        linking::link(&mut held, &budi).await.unwrap();
        common::break_audit("maju-jaya", true);

        sari.put_account(&app, free.id, account_body("maju-jaya", user("sub-sari").await.id))
            .await
            .assert_internal_server_error();
        assert_eq!(linked_user(&free).await, None);
        sari.delete_account(&app, held.id, tenant_id("maju-jaya"))
            .await
            .assert_internal_server_error();
        assert_eq!(linked_user(&held).await, Some(budi.id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn deleting_an_employee_frees_the_account(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[DELETE]).await;
        let (budi, tenant) = (user("sub-budi").await, local_tenant("maju-jaya").await);
        let mut linked = employee("maju-jaya", "E-001", Some("budi@example.test")).await;
        linking::link(&mut linked, &budi).await.unwrap();
        let unlinked = employee("maju-jaya", "E-002", None).await;

        for target in [&linked, &unlinked] {
            app.delete(format!("/employees/{}", target.id))
                .with_cookies_from(&sari.cookies)
                .form([("tenant", tenant_id("maju-jaya")), ("reason", "Data ganda")])
                .await
                .assert_status(303);
        }
        let gone = reload(&linked).await;
        assert!(gone.deleted_at.is_some());
        assert_eq!(gone.user_id, None);

        let deleted = events("employee.deleted").await;
        assert_eq!(deleted.len(), 2);
        assert_eq!(
            deleted[0].meta.0,
            json!({ "employee_number": "E-001", "user_id": budi.id })
        );
        assert_eq!(deleted[1].meta.0, json!({ "employee_number": "E-002" }));

        // The account can be linked to another record of the tenant now.
        let next = employee("maju-jaya", "E-003", Some("budi@example.test")).await;
        assert_eq!(linking::link_by_email(&budi, &[tenant.id]).await.unwrap(), 1);
        assert_eq!(linked_user(&next).await, Some(budi.id));
        // And the deleted record never gets it back.
        assert_eq!(linked_user(&linked).await, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_show_page_tells_who_is_linked_and_who_could_be(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform_with_dewi();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        let budi_person = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        work_in(&app, &platform, "sub-dewi", "sentosa").await;
        let tenant = local_tenant("maju-jaya").await;
        let (budi, sari_user) = (user("sub-budi").await, user("sub-sari").await);
        // Someone deleted who is still listed under the tenant, and Ayu, who sorts first.
        let gone = create!(User {
            sub: "sub-gone",
            name: "Akun dihapus",
            email: "deleted-9@deleted.invalid",
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();
        let ayu = create!(User {
            sub: "sub-ayu",
            name: "Ayu Lestari",
            email: "ayu@example.test",
            email_verified: true,
        })
        .await
        .unwrap();
        for person in [&gone, &ayu] {
            create!(TenantUser {
                tenant_id: tenant.id,
                user_id: person.id
            })
            .await
            .unwrap();
        }
        let mut taken = employee("maju-jaya", "E-002", None).await;
        linking::link(&mut taken, &sari_user).await.unwrap();
        let target = employee("maju-jaya", "E-001", None).await;
        grant(&sari, "maju-jaya", &[VIEW, UPDATE]).await;
        grant(&budi_person, "maju-jaya", &[VIEW]).await;

        // Ordered by name; without Dewi (another tenant), the deleted account and Sari (linked).
        sari.get(&app, format!("/employees/{}", target.id))
            .await
            .assert_ok()
            .assert_inertia()
            .component("employees/Show")
            .equals("account", Value::Null)
            .has_count("candidates", 2)
            .equals(
                "candidates",
                json!([
                    { "id": ayu.id, "name": "Ayu Lestari", "email": "ayu@example.test" },
                    { "id": budi.id, "name": "Budi Santoso", "email": "budi@example.test" },
                ]),
            );

        // A linked record shows its account, and that account is no longer on offer.
        sari.get(&app, format!("/employees/{}", taken.id))
            .await
            .assert_inertia()
            .equals(
                "account",
                json!({ "id": sari_user.id, "name": "Sari Wijaya", "email": "sari@example.test" }),
            )
            .has_count("candidates", 2);

        // Someone who may only view gets the account but no list of people.
        budi_person
            .get(&app, format!("/employees/{}", taken.id))
            .await
            .assert_ok()
            .assert_inertia()
            .equals("account.id", sari_user.id)
            .equals("candidates", Value::Null);
        budi_person
            .get(&app, format!("/employees/{}", target.id))
            .await
            .assert_inertia()
            .equals("account", Value::Null)
            .equals("candidates", Value::Null);

        // The list page is unchanged.
        sari.get(&app, "/employees")
            .await
            .assert_inertia()
            .missing("candidates")
            .missing("account");
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_candidates_are_capped_at_two_hundred(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[VIEW, UPDATE]).await;
        let tenant = local_tenant("maju-jaya").await;
        for number in 0..205 {
            let person = create!(User {
                sub: format!("sub-{number:03}"),
                name: format!("Orang {number:03}"),
                email: format!("orang{number}@example.test"),
            })
            .await
            .unwrap();
            create!(TenantUser {
                tenant_id: tenant.id,
                user_id: person.id
            })
            .await
            .unwrap();
        }
        let target = employee("maju-jaya", "E-001", None).await;

        sari.get(&app, format!("/employees/{}", target.id))
            .await
            .assert_inertia()
            .has_count("candidates", 200)
            .equals("candidates.0.name", "Orang 000")
            .equals("candidates.199.name", "Orang 199");
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_link_taken_off_by_hand_does_not_come_back_at_the_next_sign_in(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        grant(&sari, "maju-jaya", &[UPDATE]).await;
        let (budi, tenant) = (user("sub-budi").await, local_tenant("maju-jaya").await);
        let target = employee("maju-jaya", "E-001", Some(budi.email.as_str())).await;
        assert_eq!(linking::link_by_email(&budi, &[tenant.id]).await.unwrap(), 1);

        sari.delete_account(&app, target.id, tenant_id("maju-jaya"))
            .await
            .assert_status(303);

        assert_eq!(linking::link_by_email(&budi, &[tenant.id]).await.unwrap(), 0);
        assert_eq!(linked_user(&target).await, None);
        // HR may still link it again by hand.
        sari.put_account(&app, target.id, account_body("maju-jaya", budi.id))
            .await
            .assert_status(303);
        assert_eq!(linked_user(&target).await, Some(budi.id));
    })
    .await;
}
