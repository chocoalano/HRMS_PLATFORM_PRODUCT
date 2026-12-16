use crate::testing::fixtures as common;

use common::linking;

use crate::domains::employees::records::Employee;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantUser;
use common::{access_changed, create, sign_in, sso_tenant, tenant_id};
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use sso_sas::testing::FakePlatform;
use sso_sas::{Account, Identity};

/// Sari manages Maju Jaya; Dewi belongs to Maju Jaya and Sentosa.
fn platform() -> FakePlatform {
    let platform = FakePlatform::new();
    platform
        .person("sub-sari", "Sari Wijaya", "sari@example.test")
        .grant("sub-sari", vec![sso_tenant("maju-jaya", "admin")])
        .person("sub-dewi", "Dewi Lestari", "dewi@example.test")
        .grant(
            "sub-dewi",
            vec![sso_tenant("maju-jaya", "user"), sso_tenant("sentosa", "user")],
        );

    platform
}

fn dewi_in_both(platform: &FakePlatform) {
    platform.grant(
        "sub-dewi",
        vec![sso_tenant("maju-jaya", "user"), sso_tenant("sentosa", "user")],
    );
}

fn dewi_in_sentosa_only(platform: &FakePlatform) {
    platform.grant("sub-dewi", vec![sso_tenant("sentosa", "user")]);
}

async fn choose(app: &Application, cookies: &TestResponse, slug: &str) {
    app.post("/workspace")
        .with_cookies_from(cookies)
        .form([("tenant", tenant_id(slug))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(cookies).await.assert_ok();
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

async fn membership(sub: &str, slug: &str) -> TenantUser {
    TenantUser::first_where(
        TenantUser::tenant_id.eq(local_tenant(slug).await.id) & TenantUser::user_id.eq(user(sub).await.id),
    )
    .await
    .unwrap()
    .unwrap()
}

async fn revoked(sub: &str, slug: &str) -> bool {
    membership(sub, slug).await.revoked_at.is_some()
}

fn identity(sub: &str, tenants: &[&str]) -> Identity {
    Identity {
        sub: sub.to_owned(),
        name: Some("Dewi Lestari".to_owned()),
        email: Some("dewi@example.test".to_owned()),
        email_verified: true,
        tenants: tenants.iter().map(|slug| sso_tenant(slug, "user")).collect(),
    }
}

/// Sari manages employees in Maju Jaya. Dewi has been in both tenants, and the platform has since
/// taken Maju Jaya from her.
async fn dewi_lost_maju_jaya(app: &Application, platform: &FakePlatform) -> TestResponse {
    let sari = sign_in(app, platform, "sub-sari").await;
    app.get("/dashboard").with_cookies_from(&sari).await.assert_ok();
    access::sync_access(
        &user("sub-sari").await,
        &local_tenant("maju-jaya").await,
        &[],
        &[
            permission::EMPLOYEES_VIEW.to_owned(),
            permission::EMPLOYEES_CREATE.to_owned(),
            permission::EMPLOYEES_UPDATE.to_owned(),
        ],
    )
    .await
    .unwrap();

    let dewi = sign_in(app, platform, "sub-dewi").await;
    choose(app, &dewi, "maju-jaya").await;
    choose(app, &dewi, "sentosa").await;

    dewi_in_sentosa_only(platform);
    access_changed(app, platform, "sub-dewi").await;
    // The request that carries the change is the one that syncs the account. She works in Sentosa.
    app.get("/dashboard").with_cookies_from(&dewi).await.assert_ok();

    sari
}

#[laravel::test(app = create)]
async fn a_sync_marks_the_tenants_the_platform_no_longer_lists(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let dewi = sign_in(&app, &platform, "sub-dewi").await;
        choose(&app, &dewi, "maju-jaya").await;
        choose(&app, &dewi, "sentosa").await;
        assert!(!revoked("sub-dewi", "maju-jaya").await);
        assert!(!revoked("sub-dewi", "sentosa").await);

        User::sync(&identity("sub-dewi", &["sentosa"])).await.unwrap();
        assert!(revoked("sub-dewi", "maju-jaya").await);
        assert!(!revoked("sub-dewi", "sentosa").await);

        // Marked once: syncing again keeps the moment the platform let them go.
        let at = membership("sub-dewi", "maju-jaya").await.revoked_at;
        User::sync(&identity("sub-dewi", &["sentosa"])).await.unwrap();
        assert_eq!(membership("sub-dewi", "maju-jaya").await.revoked_at, at);

        // Given the tenant back, they are active again; losing every tenant marks every row.
        User::sync(&identity("sub-dewi", &["maju-jaya", "sentosa"]))
            .await
            .unwrap();
        assert!(!revoked("sub-dewi", "maju-jaya").await);
        User::sync(&identity("sub-dewi", &[])).await.unwrap();
        assert!(revoked("sub-dewi", "maju-jaya").await);
        assert!(revoked("sub-dewi", "sentosa").await);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_sync_never_touches_another_persons_memberships(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = sign_in(&app, &platform, "sub-sari").await;
        app.get("/dashboard").with_cookies_from(&sari).await.assert_ok();
        let dewi = sign_in(&app, &platform, "sub-dewi").await;
        choose(&app, &dewi, "maju-jaya").await;

        User::sync(&identity("sub-dewi", &[])).await.unwrap();

        assert!(revoked("sub-dewi", "maju-jaya").await);
        assert!(!revoked("sub-sari", "maju-jaya").await);
    })
    .await;
}

#[laravel::test(app = create)]
async fn coming_back_to_a_tenant_clears_the_mark(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let dewi = sign_in(&app, &platform, "sub-dewi").await;
        choose(&app, &dewi, "maju-jaya").await;
        let mut row = membership("sub-dewi", "maju-jaya").await;
        update!(row {
            revoked_at: Some(laravel::now().timestamp())
        })
        .await
        .unwrap();
        assert!(revoked("sub-dewi", "maju-jaya").await);

        app.get("/dashboard").with_cookies_from(&dewi).await.assert_ok();

        assert!(!revoked("sub-dewi", "maju-jaya").await);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_next_request_after_the_platform_removes_a_tenant_marks_it(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        dewi_lost_maju_jaya(&app, &platform).await;

        assert!(revoked("sub-dewi", "maju-jaya").await);
        assert!(!revoked("sub-dewi", "sentosa").await);
    })
    .await;
}

#[laravel::test(app = create)]
async fn someone_who_lost_the_tenant_is_not_linked_to_a_new_employee(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = dewi_lost_maju_jaya(&app, &platform).await;
        let dewi = user("sub-dewi").await;

        // The same address, newly hired in Maju Jaya and in Sentosa, where she still works.
        app.post("/employees")
            .with_cookies_from(&sari)
            .form([
                ("tenant", tenant_id("maju-jaya")),
                ("employee_number", "M-001"),
                ("full_name", "Karyawan Baru"),
                ("email", "dewi@example.test"),
                ("status", "active"),
            ])
            .await
            .assert_redirect();
        let hired = Employee::first_where(Employee::employee_number.eq("M-001"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(hired.user_id, None);

        let mut elsewhere = create!(Employee {
            tenant_id: local_tenant("sentosa").await.id,
            employee_number: "S-001",
            full_name: "Dewi",
            email: "dewi@example.test",
        })
        .await
        .unwrap();
        linking::link_new(&mut elsewhere).await.unwrap();
        assert_eq!(elsewhere.user_id, Some(dewi.id));

        // Given the tenant back, her next sync links the record that waited for her.
        dewi_in_both(&platform);
        User::sync(&identity("sub-dewi", &["maju-jaya", "sentosa"]))
            .await
            .unwrap();
        assert!(!revoked("sub-dewi", "maju-jaya").await);
        assert_eq!(Employee::find_or_fail(hired.id).await.unwrap().user_id, Some(dewi.id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn someone_who_lost_the_tenant_is_not_on_offer_and_cannot_be_linked_by_hand(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = dewi_lost_maju_jaya(&app, &platform).await;
        let dewi = user("sub-dewi").await;
        let target = create!(Employee {
            tenant_id: local_tenant("maju-jaya").await.id,
            employee_number: "M-002",
            full_name: "Karyawan",
        })
        .await
        .unwrap();

        app.get(format!("/employees/{}", target.id))
            .with_cookies_from(&sari)
            .await
            .assert_ok()
            .assert_inertia()
            .has_count("candidates", 1);
        app.put(format!("/employees/{}/account", target.id))
            .with_cookies_from(&sari)
            .from(&format!("/employees/{}", target.id))
            .form([("tenant", tenant_id("maju-jaya")), ("user_id", &dewi.id.to_string())])
            .await
            .assert_redirect_back_with_errors(&["user_id"]);
        assert_eq!(Employee::find_or_fail(target.id).await.unwrap().user_id, None);

        // Still a member of Sentosa, and listed when the platform gives Maju Jaya back.
        assert!(!revoked("sub-dewi", "sentosa").await);
        assert!(
            linking::available(local_tenant("sentosa").await.id, dewi.id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            linking::available(local_tenant("maju-jaya").await.id, dewi.id)
                .await
                .unwrap()
                .is_none()
        );

        dewi_in_both(&platform);
        User::sync(&identity("sub-dewi", &["maju-jaya", "sentosa"]))
            .await
            .unwrap();
        app.get(format!("/employees/{}", target.id))
            .with_cookies_from(&sari)
            .await
            .assert_inertia()
            .has_count("candidates", 2);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_sync_remembers_whom_the_person_administers(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let dewi = sign_in(&app, &platform, "sub-dewi").await;
        choose(&app, &dewi, "maju-jaya").await;
        choose(&app, &dewi, "sentosa").await;
        assert!(!membership("sub-dewi", "maju-jaya").await.is_admin);

        let mut promoted = identity("sub-dewi", &["sentosa"]);
        promoted.tenants.push(sso_tenant("maju-jaya", "admin"));
        User::sync(&promoted).await.unwrap();
        assert!(membership("sub-dewi", "maju-jaya").await.is_admin);
        assert!(!membership("sub-dewi", "sentosa").await.is_admin);

        User::sync(&identity("sub-dewi", &["maju-jaya", "sentosa"]))
            .await
            .unwrap();
        assert!(!membership("sub-dewi", "maju-jaya").await.is_admin);
    })
    .await;
}
