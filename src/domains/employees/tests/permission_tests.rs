use crate::testing::fixtures as common;

use crate::domains::employees::records::Employee;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantUser;
use common::{create, sign_in, sso_tenant, tenant_id};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

const MANAGE: &str = permission::PERMISSIONS_MANAGE;

/// Sari administers HRMS in Maju Jaya and works in Sentosa as a plain user. Budi and Citra work in
/// Maju Jaya, Citra also in Sentosa, and Dewi in Sentosa only.
fn platform() -> FakePlatform {
    let platform = FakePlatform::new();
    platform
        .person("sub-sari", "Sari Wijaya", "sari@example.test")
        .grant(
            "sub-sari",
            vec![sso_tenant("maju-jaya", "admin"), sso_tenant("sentosa", "user")],
        )
        .person("sub-budi", "Budi Santoso", "budi@example.test")
        .grant("sub-budi", vec![sso_tenant("maju-jaya", "user")])
        .person("sub-citra", "Citra Dewi", "citra@example.test")
        .grant(
            "sub-citra",
            vec![sso_tenant("maju-jaya", "user"), sso_tenant("sentosa", "user")],
        )
        .person("sub-dewi", "Dewi Lestari", "dewi@example.test")
        .grant("sub-dewi", vec![sso_tenant("sentosa", "user")]);

    platform
}

struct Person {
    cookies: TestResponse,
}

impl Person {
    fn get(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.get(uri.into()).with_cookies_from(&self.cookies)
    }

    /// The form the edit page submits, opened for `tenant`.
    fn put(&self, app: &Application, id: u64, body: Vec<(String, String)>) -> TestRequest {
        app.put(format!("/people/{id}"))
            .with_cookies_from(&self.cookies)
            .from(&format!("/people/{id}/edit"))
            .form(body)
    }
}

async fn work_in(app: &Application, platform: &FakePlatform, sub: &'static str, slug: &str) -> Person {
    let cookies = sign_in(app, platform, sub).await;
    if matches!(sub, "sub-sari" | "sub-citra") {
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id(slug))])
            .await
            .assert_redirect();
    }
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();

    Person { cookies }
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

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Replaces what the person holds in the tenant.
async fn set_access(sub: &str, slug: &str, roles: &[&str], permissions: &[&str]) {
    common::in_tenant(slug, async || {
        access::sync_access(
            &user(sub).await,
            &local_tenant(slug).await,
            &names(roles),
            &names(permissions),
        )
        .await
        .unwrap();
    })
    .await
}

async fn roles_of(sub: &str, slug: &str) -> Vec<String> {
    common::in_tenant(slug, async || {
        access::roles(&user(sub).await, &local_tenant(slug).await)
            .await
            .unwrap()
    })
    .await
}

async fn direct_of(sub: &str, slug: &str) -> Vec<String> {
    common::in_tenant(slug, async || {
        access::direct_permissions(&user(sub).await, &local_tenant(slug).await)
            .await
            .unwrap()
    })
    .await
}

async fn events() -> Vec<AuditEvent> {
    common::across_tenants(async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("access.updated"))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

/// The form with the tenant it was opened for, the roles and the permissions.
fn body(slug: &str, roles: &[&str], permissions: &[&str]) -> Vec<(String, String)> {
    let mut body = vec![("tenant".to_owned(), tenant_id(slug).to_owned())];
    body.extend(roles.iter().map(|name| ("roles[]".to_owned(), (*name).to_owned())));
    body.extend(
        permissions
            .iter()
            .map(|name| ("permissions[]".to_owned(), (*name).to_owned())),
    );

    body
}

/// A person of the tenant who never signed in through a test, listed in `tenant_users`.
async fn member(slug: &str, sub: &str, name: &str) -> User {
    let person = create!(User {
        sub: sub,
        name: name,
        email: format!("{sub}@example.test"),
        email_verified: true,
    })
    .await
    .unwrap();
    create!(TenantUser {
        tenant_id: local_tenant(slug).await.id,
        user_id: person.id
    })
    .await
    .unwrap();

    person
}

/// Maju Jaya with Sari (administrator) and Budi, both signed in and seen.
async fn maju_jaya(app: &Application, platform: &FakePlatform) -> (Person, Person) {
    let sari = work_in(app, platform, "sub-sari", "maju-jaya").await;
    let budi = work_in(app, platform, "sub-budi", "maju-jaya").await;

    (sari, budi)
}

#[laravel::test(app = create)]
async fn only_permission_managers_can_open_it(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, budi) = maju_jaya(&app, &platform).await;
        let sari_user = user("sub-sari").await;

        // A platform administrator needs no grant.
        assert!(direct_of("sub-sari", "maju-jaya").await.is_empty());
        sari.get(&app, "/people")
            .await
            .assert_ok()
            .assert_inertia()
            .component("people/Index");
        sari.get(&app, format!("/people/{}/edit", user("sub-budi").await.id))
            .await
            .assert_ok()
            .assert_inertia()
            .component("people/Edit");

        // Plain members and HR managers without the permission are refused on all three routes.
        for (roles, direct) in [
            (vec![], vec![]),
            (vec!["hr_manager"], vec![]),
            (vec![], vec!["employees.update"]),
        ] {
            set_access("sub-budi", "maju-jaya", &roles, &direct).await;
            budi.get(&app, "/people").await.assert_forbidden();
            budi.get(&app, format!("/people/{}/edit", sari_user.id))
                .await
                .assert_forbidden();
            budi.put(&app, sari_user.id, body("maju-jaya", &["hr_officer"], &[]))
                .await
                .assert_forbidden();
        }
        assert_eq!(roles_of("sub-sari", "maju-jaya").await, ["employee"]);

        // The permission itself opens it, for someone who is not an administrator.
        set_access("sub-budi", "maju-jaya", &[], &[MANAGE]).await;
        budi.get(&app, "/people").await.assert_ok();
        budi.get(&app, format!("/people/{}/edit", sari_user.id))
            .await
            .assert_ok();
    })
    .await;
}

#[laravel::test(app = create)]
async fn lists_only_people_of_the_tenant(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        work_in(&app, &platform, "sub-dewi", "sentosa").await;
        let maju = local_tenant("maju-jaya").await;
        member("maju-jaya", "sub-ayu", "Ayu Lestari").await;
        let mut gone = member("maju-jaya", "sub-gone", "Akun dihapus").await;
        update!(gone {
            deleted_at: Some(laravel::now().timestamp())
        })
        .await
        .unwrap();
        let left = member("maju-jaya", "sub-left", "Ayah Pergi").await;
        let mut row = TenantUser::first_where(TenantUser::user_id.eq(left.id))
            .await
            .unwrap()
            .unwrap();
        update!(row {
            revoked_at: Some(laravel::now().timestamp())
        })
        .await
        .unwrap();
        set_access(
            "sub-budi",
            "maju-jaya",
            &["employee", "hr_officer"],
            &["employees.export", "employees.delete"],
        )
        .await;
        let budi = user("sub-budi").await;
        create!(Employee {
            tenant_id: maju.id,
            employee_number: "E-001",
            full_name: "Budi S.",
            user_id: Some(budi.id),
        })
        .await
        .unwrap();

        let page = sari.get(&app, "/people").await.assert_ok().assert_inertia();
        page.equals("tenant", tenant_id("maju-jaya"))
            .has_count("people.data", 3)
            .equals("people.data.0.name", "Ayu Lestari")
            .equals("people.data.0.roles", json!([]))
            .equals("people.data.0.permissions", json!([]))
            .equals("people.data.0.employee", Value::Null)
            .equals("people.data.1.id", budi.id)
            .equals("people.data.1.name", "Budi Santoso")
            .equals("people.data.1.email", "budi@example.test")
            .equals("people.data.1.roles", json!(["employee", "hr_officer"]))
            // Only what is granted directly, not what the roles hold.
            .equals(
                "people.data.1.permissions",
                json!(["employees.delete", "employees.export"]),
            )
            .equals(
                "people.data.1.employee",
                json!({ "employee_number": "E-001", "full_name": "Budi S." }),
            )
            .equals("people.data.2.name", "Sari Wijaya")
            .equals("roles", json!(["employee", "hr_officer", "hr_manager"]))
            .equals("permissions", json!(permission::ALL.to_vec()));
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_deleted_employee_is_not_shown_beside_the_person(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "E-001",
            full_name: "Budi S.",
            user_id: Some(user("sub-budi").await.id),
            deleted_at: Some(laravel::now().timestamp()),
        })
        .await
        .unwrap();

        sari.get(&app, "/people")
            .await
            .assert_inertia()
            .equals("people.data.0.employee", Value::Null);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_list_is_paged_by_fifty(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        for number in 0..49 {
            member("maju-jaya", &format!("sub-{number:03}"), &format!("Orang {number:03}")).await;
        }

        sari.get(&app, "/people")
            .await
            .assert_inertia()
            .has_count("people.data", 50)
            .equals("people.total", 51)
            .equals("people.data.0.name", "Budi Santoso");
        sari.get(&app, "/people?page=2")
            .await
            .assert_inertia()
            .has_count("people.data", 1)
            .equals("people.data.0.name", "Sari Wijaya");
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_edit_page_carries_the_person_and_what_can_be_chosen(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        set_access("sub-budi", "maju-jaya", &["hr_officer"], &["employees.delete"]).await;
        let budi = user("sub-budi").await;

        sari.get(&app, format!("/people/{}/edit", budi.id))
            .await
            .assert_ok()
            .assert_inertia()
            .equals("tenant", tenant_id("maju-jaya"))
            .equals(
                "person",
                json!({ "id": budi.id, "name": "Budi Santoso", "email": "budi@example.test" }),
            )
            .equals("roles", json!(["hr_officer"]))
            .equals("permissions", json!(["employees.delete"]))
            .equals("available_roles", json!(["employee", "hr_officer", "hr_manager"]))
            .equals("available_permissions", json!(permission::ALL.to_vec()));
    })
    .await;
}

#[laravel::test(app = create)]
async fn assigning_a_role_takes_effect_on_the_next_request(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;
        budi.get(&app, "/employees").await.assert_forbidden();

        sari.put(&app, id, body("maju-jaya", &["employee", "hr_officer"], &[]))
            .await
            .assert_status(303)
            .assert_redirect_to("/people");
        budi.get(&app, "/employees").await.assert_ok();
        assert_eq!(roles_of("sub-budi", "maju-jaya").await, ["employee", "hr_officer"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn revoking_removes_access(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;
        set_access("sub-budi", "maju-jaya", &["hr_officer"], &["employees.delete"]).await;
        budi.get(&app, "/employees").await.assert_ok();

        // Nothing is sent: no roles and no permissions means none held.
        sari.put(&app, id, body("maju-jaya", &[], &[]))
            .await
            .assert_status(303)
            .assert_redirect_to("/people");

        budi.get(&app, "/employees").await.assert_forbidden();
        assert!(roles_of("sub-budi", "maju-jaya").await.is_empty());
        assert!(direct_of("sub-budi", "maju-jaya").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_direct_permission_alone_is_enough_and_the_flash_is_in_indonesian(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;

        sari.put(&app, id, body("maju-jaya", &["employee"], &["employees.view"]))
            .follow_redirects()
            .await
            .assert_ok()
            .assert_inertia()
            .component("people/Index")
            .flash("toast", "Akses diperbarui.");
        budi.get(&app, "/employees").await.assert_ok();

        sari.put(&app, id, body("maju-jaya", &["employee"], &["employees.view"]))
            .follow_redirects()
            .await
            .assert_inertia()
            .flash("toast", "Tidak ada perubahan akses.");
    })
    .await;
}

#[laravel::test(app = create)]
async fn changes_are_audited_with_before_and_after(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        let budi = user("sub-budi").await;
        set_access("sub-budi", "maju-jaya", &["employee"], &["employees.view"]).await;

        sari.put(
            &app,
            budi.id,
            body("maju-jaya", &["hr_officer", "employee"], &["employees.export"]),
        )
        .await
        .assert_status(303);

        let recorded = events().await;
        assert_eq!(recorded.len(), 1);
        let event = &recorded[0];
        assert_eq!(event.tenant_id, local_tenant("maju-jaya").await.id);
        assert_eq!(event.actor_user_id, Some(user("sub-sari").await.id));
        assert_eq!(event.subject, Some(budi.id.to_string()));
        assert_eq!(
            event.meta.0,
            json!({
                "roles_before": ["employee"],
                "roles_after": ["employee", "hr_officer"],
                "permissions_before": ["employees.view"],
                "permissions_after": ["employees.export"],
            })
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_request_that_changes_nothing_writes_no_audit_event(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;
        set_access("sub-budi", "maju-jaya", &["hr_officer"], &["employees.delete"]).await;

        // The same names in another order, with a repeated one.
        sari.put(
            &app,
            id,
            body("maju-jaya", &["hr_officer", "hr_officer"], &["employees.delete"]),
        )
        .await
        .assert_status(303)
        .assert_redirect_to("/people");

        assert!(events().await.is_empty());
        assert_eq!(roles_of("sub-budi", "maju-jaya").await, ["hr_officer"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_person_of_another_tenant_is_not_found(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        work_in(&app, &platform, "sub-dewi", "sentosa").await;
        let dewi = user("sub-dewi").await;
        set_access("sub-dewi", "sentosa", &["employee"], &[]).await;

        sari.get(&app, format!("/people/{}/edit", dewi.id))
            .await
            .assert_not_found();
        sari.put(&app, dewi.id, body("maju-jaya", &["hr_manager"], &[]))
            .await
            .assert_not_found();
        sari.get(&app, "/people/987654/edit").await.assert_not_found();
        sari.put(&app, 987_654, body("maju-jaya", &[], &[]))
            .await
            .assert_not_found();

        assert_eq!(roles_of("sub-dewi", "sentosa").await, ["employee"]);
        assert!(roles_of("sub-dewi", "maju-jaya").await.is_empty());
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn deleted_and_revoked_people_are_not_found(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        let mut gone = member("maju-jaya", "sub-gone", "Akun dihapus").await;
        update!(gone {
            deleted_at: Some(laravel::now().timestamp())
        })
        .await
        .unwrap();
        let left = member("maju-jaya", "sub-left", "Ayah Pergi").await;
        let mut row = TenantUser::first_where(TenantUser::user_id.eq(left.id))
            .await
            .unwrap()
            .unwrap();
        update!(row {
            revoked_at: Some(laravel::now().timestamp())
        })
        .await
        .unwrap();

        for id in [gone.id, left.id] {
            sari.get(&app, format!("/people/{id}/edit")).await.assert_not_found();
            sari.put(&app, id, body("maju-jaya", &["hr_manager"], &[]))
                .await
                .assert_not_found();
        }
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn unknown_roles_and_permissions_are_rejected_with_422(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;
        set_access("sub-budi", "maju-jaya", &["employee"], &[]).await;

        sari.put(&app, id, body("maju-jaya", &["employee", "super_admin"], &[]))
            .await
            .assert_redirect_back_with_errors(&["roles"])
            .assert_invalid_messages(&[("roles", "Peran yang dipilih tidak dikenal.")]);
        sari.put(&app, id, body("maju-jaya", &[], &["employees.fly"]))
            .await
            .assert_redirect_back_with_errors(&["permissions"])
            .assert_invalid_messages(&[("permissions", "Izin yang dipilih tidak dikenal.")]);
        // A permission name is not a role, and the other way round; case counts.
        sari.put(&app, id, body("maju-jaya", &["employees.view"], &[]))
            .await
            .assert_redirect_back_with_errors(&["roles"]);
        sari.put(&app, id, body("maju-jaya", &[], &["hr_officer"]))
            .await
            .assert_redirect_back_with_errors(&["permissions"]);
        sari.put(&app, id, body("maju-jaya", &["HR_Officer"], &[]))
            .await
            .assert_redirect_back_with_errors(&["roles"]);

        assert_eq!(roles_of("sub-budi", "maju-jaya").await, ["employee"]);
        assert!(direct_of("sub-budi", "maju-jaya").await.is_empty());
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn only_platform_administrators_change_who_manages_permissions(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, budi) = maju_jaya(&app, &platform).await;
        let citra = work_in(&app, &platform, "sub-citra", "maju-jaya").await;
        let (budi_id, citra_id) = (user("sub-budi").await.id, user("sub-citra").await.id);
        // Budi manages permissions through a grant, without being a platform administrator.
        set_access("sub-budi", "maju-jaya", &[], &[MANAGE]).await;

        // He may not hand it out ...
        budi.put(&app, citra_id, body("maju-jaya", &[], &[MANAGE]))
            .await
            .assert_redirect_back_with_errors(&["permissions"])
            .assert_invalid_messages(&[(
                "permissions",
                "Hanya admin platform yang boleh mengubah izin kelola izin.",
            )]);
        assert!(direct_of("sub-citra", "maju-jaya").await.is_empty());
        citra.get(&app, "/people").await.assert_forbidden();

        // ... but may change everything else of someone else.
        budi.put(&app, citra_id, body("maju-jaya", &["hr_manager"], &["employees.view"]))
            .await
            .assert_status(303);
        assert_eq!(roles_of("sub-citra", "maju-jaya").await, ["hr_manager"]);

        // The administrator hands it out ...
        sari.put(
            &app,
            citra_id,
            body("maju-jaya", &["hr_manager"], &["employees.view", MANAGE]),
        )
        .await
        .assert_status(303);
        citra.get(&app, "/people").await.assert_ok();

        // ... and Budi cannot take it from her, nor touch his own access at all.
        budi.put(&app, citra_id, body("maju-jaya", &["hr_manager"], &["employees.view"]))
            .await
            .assert_redirect_back_with_errors(&["permissions"]);
        budi.put(&app, budi_id, body("maju-jaya", &[], &[]))
            .await
            .assert_forbidden();
        citra.get(&app, "/people").await.assert_ok();
        assert_eq!(direct_of("sub-budi", "maju-jaya").await, [MANAGE]);

        // The administrator may take it away.
        sari.put(&app, citra_id, body("maju-jaya", &["hr_manager"], &["employees.view"]))
            .await
            .assert_status(303);
        citra.get(&app, "/people").await.assert_forbidden();
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_manager_who_is_not_an_administrator_cannot_change_their_own_access(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (_sari, budi) = maju_jaya(&app, &platform).await;
        work_in(&app, &platform, "sub-citra", "maju-jaya").await;
        let (budi_id, citra_id) = (user("sub-budi").await.id, user("sub-citra").await.id);
        set_access("sub-budi", "maju-jaya", &["hr_officer"], &[MANAGE]).await;

        budi.get(&app, format!("/people/{budi_id}/edit"))
            .await
            .assert_forbidden();
        // Not more power, not less, not even the same again.
        for (roles, permissions) in [
            (vec!["hr_manager"], vec![MANAGE, "employees.delete"]),
            (vec![], vec![MANAGE]),
            (vec!["hr_officer"], vec![MANAGE]),
            (vec!["no_such_role"], vec![]),
        ] {
            budi.put(&app, budi_id, body("maju-jaya", &roles, &permissions))
                .await
                .assert_forbidden();
        }
        assert_eq!(roles_of("sub-budi", "maju-jaya").await, ["hr_officer"]);
        assert_eq!(direct_of("sub-budi", "maju-jaya").await, [MANAGE]);
        assert!(events().await.is_empty());

        // Someone else's access he still manages, and the list says which row is his.
        budi.get(&app, format!("/people/{citra_id}/edit")).await.assert_ok();
        budi.put(&app, citra_id, body("maju-jaya", &["hr_officer"], &[]))
            .await
            .assert_status(303);
        assert_eq!(roles_of("sub-citra", "maju-jaya").await, ["hr_officer"]);
        budi.get(&app, "/people")
            .await
            .assert_inertia()
            .equals("people.data.0.id", budi_id)
            .equals("people.data.0.is_self", true)
            .equals("people.data.1.is_self", false)
            .equals("people.data.2.is_self", false);
    })
    .await;
}

#[laravel::test(app = create)]
async fn permission_comes_before_the_tenant_check_and_the_tenant_check_before_validation(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;
        let sentosa = body("sentosa", &["no_such_role"], &[]);

        // Someone who may not manage permissions gets 403 whatever they send.
        budi.put(&app, id, sentosa.clone()).await.assert_forbidden();
        budi.put(&app, id, vec![]).await.assert_forbidden();

        // A manager with a form opened for another tenant gets 409, also when its fields are wrong.
        sari.put(&app, id, sentosa).await.assert_status(409);
        sari.put(&app, id, vec![("roles[]".into(), "hr_manager".into())])
            .await
            .assert_status(409);
        sari.put(&app, id, body("sentosa", &["hr_manager"], &[]))
            .await
            .assert_status(409);

        // With the right tenant the fields are judged.
        sari.put(&app, id, body("maju-jaya", &["no_such_role"], &[]))
            .await
            .assert_redirect_back_with_errors(&["roles"]);
        assert_eq!(roles_of("sub-budi", "maju-jaya").await, ["employee"]);
        assert!(events().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_form_left_open_in_another_tab_cannot_write_into_the_tenant_chosen_since(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        work_in(&app, &platform, "sub-citra", "maju-jaya").await;
        let citra = user("sub-citra").await;
        set_access("sub-sari", "sentosa", &[], &[MANAGE]).await;

        let page = sari
            .get(&app, format!("/people/{}/edit", citra.id))
            .await
            .assert_inertia();
        page.equals("tenant", tenant_id("maju-jaya"));

        // Sari moves to Sentosa in another tab, where she manages permissions through a grant, and
        // Citra works there too. The old tab still submits what it was opened for.
        app.post("/workspace")
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_redirect();
        app.get("/dashboard").with_cookies_from(&sari.cookies).await.assert_ok();
        sari.put(&app, citra.id, body("maju-jaya", &["hr_manager"], &[]))
            .await
            .assert_status(409);

        assert!(roles_of("sub-citra", "sentosa").await.is_empty());
        assert_eq!(roles_of("sub-citra", "maju-jaya").await, ["employee"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn changing_a_person_in_one_tenant_never_changes_them_in_another(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        let citra = work_in(&app, &platform, "sub-citra", "maju-jaya").await;
        app.post("/workspace")
            .with_cookies_from(&citra.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_redirect();
        app.get("/dashboard")
            .with_cookies_from(&citra.cookies)
            .await
            .assert_ok();
        set_access("sub-citra", "sentosa", &["hr_officer"], &["employees.delete"]).await;
        set_access("sub-citra", "maju-jaya", &["employee"], &[]).await;
        let id = user("sub-citra").await.id;

        sari.put(&app, id, body("maju-jaya", &["hr_manager"], &["employees.export"]))
            .await
            .assert_status(303);
        assert_eq!(roles_of("sub-citra", "maju-jaya").await, ["hr_manager"]);
        assert_eq!(direct_of("sub-citra", "maju-jaya").await, ["employees.export"]);
        assert_eq!(roles_of("sub-citra", "sentosa").await, ["hr_officer"]);
        assert_eq!(direct_of("sub-citra", "sentosa").await, ["employees.delete"]);

        sari.put(&app, id, body("maju-jaya", &[], &[])).await.assert_status(303);
        assert_eq!(roles_of("sub-citra", "sentosa").await, ["hr_officer"]);
        assert_eq!(direct_of("sub-citra", "sentosa").await, ["employees.delete"]);

        let maju = local_tenant("maju-jaya").await.id;
        let recorded = events().await;
        assert_eq!(recorded.len(), 2);
        assert!(recorded.iter().all(|event| event.tenant_id == maju));
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_platform_administrator_keeps_the_screen_when_every_grant_is_gone(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-sari").await.id;
        set_access("sub-sari", "maju-jaya", &["hr_manager"], &[MANAGE]).await;

        // An administrator may change their own access: it is how the first one gets a role at all.
        sari.get(&app, format!("/people/{id}/edit"))
            .await
            .assert_ok()
            .assert_inertia()
            .component("people/Edit");
        sari.get(&app, "/people")
            .await
            .assert_inertia()
            .equals("people.data.1.id", id)
            .equals("people.data.1.is_self", true);
        sari.put(&app, id, body("maju-jaya", &[], &[])).await.assert_status(303);

        assert!(roles_of("sub-sari", "maju-jaya").await.is_empty());
        assert!(direct_of("sub-sari", "maju-jaya").await.is_empty());
        sari.get(&app, "/people").await.assert_ok();
        sari.put(&app, id, body("maju-jaya", &["hr_manager"], &[]))
            .await
            .assert_status(303);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_change_whose_audit_event_fails_is_not_kept(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;
        set_access("sub-budi", "maju-jaya", &["employee"], &["employees.view"]).await;
        common::break_audit("maju-jaya", true);

        sari.put(&app, id, body("maju-jaya", &["hr_manager"], &["employees.export"]))
            .await
            .assert_internal_server_error();

        assert_eq!(roles_of("sub-budi", "maju-jaya").await, ["employee"]);
        assert_eq!(direct_of("sub-budi", "maju-jaya").await, ["employees.view"]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_json_form_with_empty_lists_clears_access(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let (sari, _budi) = maju_jaya(&app, &platform).await;
        let id = user("sub-budi").await.id;
        set_access("sub-budi", "maju-jaya", &["hr_officer"], &["employees.view"]).await;

        app.put(format!("/people/{id}"))
            .with_cookies_from(&sari.cookies)
            .from(&format!("/people/{id}/edit"))
            .json(json!({ "tenant": tenant_id("maju-jaya"), "roles": [], "permissions": [] }))
            .await
            .assert_status(303);

        assert!(roles_of("sub-budi", "maju-jaya").await.is_empty());
        assert!(direct_of("sub-budi", "maju-jaya").await.is_empty());
    })
    .await;
}
