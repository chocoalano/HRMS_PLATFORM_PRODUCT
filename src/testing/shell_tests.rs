use crate::testing::fixtures as common;

use std::path::PathBuf;

use crate::shared::auth::User;
use crate::shared::auth::access;
use crate::shared::tenancy::Tenant;
use common::{create, platform, sign_in, tenant_id};
use laravel::inertia::AssertablePage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

/// Signs in and works in the tenant with this slug.
async fn work_in(app: &Application, platform: &FakePlatform, sub: &str, slug: &str) -> TestResponse {
    let signed_in = sign_in(app, platform, sub).await;
    switch_to(app, &signed_in, slug).await;

    signed_in
}

async fn switch_to(app: &Application, signed_in: &TestResponse, slug: &str) {
    app.post("/workspace")
        .with_cookies_from(signed_in)
        .form([("tenant", tenant_id(slug))])
        .await
        .assert_redirect();
}

async fn page(app: &Application, signed_in: &TestResponse, uri: &str) -> AssertablePage {
    app.get(uri)
        .with_cookies_from(signed_in)
        .await
        .assert_ok()
        .assert_inertia()
}

/// Every permission, each held only when named in `held`.
fn can(held: &[&str]) -> Value {
    let all = [
        "employees.view",
        "employees.create",
        "employees.update",
        "employees.delete",
        "employees.import",
        "employees.export",
        "employees.invite",
        "employees.sensitive",
        "permissions.manage",
        "self.view",
        "self.update",
        "attendance.view",
        "attendance.manage",
        "attendance.approve",
        "leave.manage",
        "overtime.manage",
        "payroll.manage",
        "payroll.lock",
        "payroll.reopen",
        "reimbursement.manage",
        "cash_advance.manage",
        "announcements.manage",
        "notifications.manage",
        "integrations.manage",
        "statutory.manage",
        "earned_wage.manage",
        "ats.request",
        "ats.recruit",
        "ats.evaluate",
        "ats.manage",
        "onboarding.work",
        "performance.manage",
        "lms.manage",
        "analytics.view",
        "analytics.manage",
        "analytics.export",
        "audit.view",
        "audit.manage",
    ];
    assert!(
        held.iter().all(|name| all.contains(name)),
        "unknown permission in {held:?}"
    );

    all.iter()
        .map(|name| ((*name).to_owned(), json!(held.contains(name))))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

async fn grant(sub: &str, slug: &str, roles: &[&str]) {
    common::in_tenant(slug, async || {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id(slug)))
            .await
            .unwrap()
            .unwrap();
        let roles: Vec<String> = roles.iter().map(|role| (*role).to_owned()).collect();

        access::sync_access(&user, &tenant, &roles, &[]).await.unwrap();
    })
    .await
}

#[laravel::test(app = create)]
async fn shared_props_expose_the_user_the_active_tenant_and_permissions(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in(&app, &platform, "sub-budi").await;

        page(&app, &budi, "/dashboard")
            .await
            .component("Dashboard")
            .equals(
                "auth.user",
                json!({ "name": "Budi Santoso", "email": "budi@example.test" }),
            )
            .equals("auth.tenant", json!({ "name": "Maju Jaya", "slug": "maju-jaya" }))
            .equals(
                "auth.tenants",
                json!([{ "id": tenant_id("maju-jaya"), "name": "Maju Jaya", "slug": "maju-jaya" }]),
            )
            .has("auth.can")
            .equals("auth.can", can(&["self.view", "self.update"]))
            .equals("auth.is_admin", false)
            .equals("auth.tenant.slug", "maju-jaya");
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_guest_gets_null_auth(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/")
            .await
            .assert_ok()
            .assert_inertia()
            .component("Welcome")
            .equals("appName", "HRMS")
            .equals(
                "auth",
                json!({
                    "user": null,
                    "tenant": null,
                    "tenants": [],
                    "can": can(&[]),
                    "is_admin": false,
                    "restricted": false,
                    "unread": 0,
                    "time_zone": { "name": "Asia/Jakarta", "label": "WIB - Asia/Jakarta (UTC+7)" },
                }),
            );
    })
    .await;
}

/// The root view rendered from a copy of `resources/views/app.html` while Vite's dev server is
/// "running", so the asset tags name the source entries instead of built files.
fn create_with_vite_running() -> Application {
    let base = vite_base();
    std::fs::create_dir_all(base.join("resources/views")).unwrap();
    std::fs::create_dir_all(base.join("public")).unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/views/app.html"),
        base.join("resources/views/app.html"),
    )
    .unwrap();
    std::fs::write(base.join("public/hot"), "http://localhost:5173").unwrap();

    common::configure(&FakePlatform::new())
        .with_envs([
            ("APP_BASE_PATH", base.to_string_lossy().as_ref()),
            ("APP_DEBUG", "true"),
        ])
        .create()
}

fn vite_base() -> PathBuf {
    std::env::temp_dir().join(format!("hrms-shell-vite-{}", std::process::id()))
}

#[laravel::test(app = create_with_vite_running)]
async fn the_page_title_and_root_view_load_the_vue_entry(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let response = app.get("/").await;

        response
            .assert_ok()
            .assert_see_html(r#"<html lang="id">"#)
            .assert_see_html(r#"src="http://localhost:5173/resources/js/app.ts""#)
            .assert_see_html(r#"src="http://localhost:5173/resources/js/pages/Welcome.vue""#)
            .assert_see_html(r#"<meta name="csrf-token" content=""#)
            .assert_dont_see_html("@react-refresh")
            .assert_dont_see_html(".tsx");
        response.assert_head().title("HRMS");

        std::fs::remove_dir_all(vite_base()).ok();
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_picker_page_gets_the_person_and_their_tenants_but_no_permissions(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = sign_in(&app, &platform, "sub-sari").await;

        page(&app, &sari, "/workspaces")
            .await
            .component("Workspaces")
            .equals(
                "auth.user",
                json!({ "name": "Sari Wijaya", "email": "sari@example.test" }),
            )
            .equals("auth.tenant", Value::Null)
            .equals(
                "auth.tenants",
                json!([
                    { "id": tenant_id("maju-jaya"), "name": "Maju Jaya", "slug": "maju-jaya" },
                    { "id": tenant_id("sentosa"), "name": "Sentosa", "slug": "sentosa" },
                ]),
            )
            .equals("auth.can", can(&[]))
            .equals("auth.is_admin", false);
    })
    .await;
}

#[laravel::test(app = create)]
async fn can_is_per_active_tenant(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "sentosa").await;
        page(&app, &sari, "/dashboard").await;
        switch_to(&app, &sari, "maju-jaya").await;
        page(&app, &sari, "/dashboard").await;
        grant("sub-sari", "maju-jaya", &["employee", "hr_officer"]).await;

        page(&app, &sari, "/dashboard")
            .await
            .equals("auth.tenant.slug", "maju-jaya")
            .equals(
                "auth.can",
                can(&[
                    "employees.view",
                    "employees.create",
                    "employees.update",
                    "employees.import",
                    "employees.export",
                    "employees.invite",
                    "permissions.manage",
                    "self.view",
                    "self.update",
                    "attendance.view",
                    "attendance.manage",
                    "leave.manage",
                    "overtime.manage",
                    "reimbursement.manage",
                    "announcements.manage",
                    "notifications.manage",
                    "ats.request",
                    "ats.recruit",
                    "analytics.view",
                ]),
            );

        switch_to(&app, &sari, "sentosa").await;
        page(&app, &sari, "/dashboard")
            .await
            .equals("auth.tenant", json!({ "name": "Sentosa", "slug": "sentosa" }))
            .equals("auth.can", can(&["self.view", "self.update"]));
    })
    .await;
}

#[laravel::test(app = create)]
async fn admin_flag_is_true_only_for_platform_admins(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;

        page(&app, &sari, "/dashboard")
            .await
            .equals("auth.is_admin", true)
            .equals(
                "auth.can",
                can(&["employees.invite", "permissions.manage", "self.view", "self.update"]),
            );
        page(&app, &budi, "/dashboard")
            .await
            .equals("auth.is_admin", false)
            .equals("auth.can", can(&["self.view", "self.update"]));

        // Sari is a plain user in Sentosa.
        switch_to(&app, &sari, "sentosa").await;
        page(&app, &sari, "/dashboard").await.equals("auth.is_admin", false);
    })
    .await;
}

#[laravel::test(app = create)]
async fn shared_props_do_not_leak_other_fields(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in(&app, &platform, "sub-budi").await;

        let response = app.get("/dashboard").with_cookies_from(&budi).await;
        response.assert_ok().assert_inertia().scope("auth", |auth| {
            auth.has("user")
                .has("tenant")
                .has("tenants")
                .has("can")
                .has("is_admin")
                .has("restricted")
                .has("unread")
                .scope("time_zone", |zone| zone.has("name").has("label"))
                .scope("user", |user| user.has("name").has("email"))
                .scope("tenant", |tenant| tenant.has("name").has("slug"))
                .each("tenants", |tenant| tenant.has("id").has("name").has("slug"))
                .has_count("can", 38)
        });
        response
            .assert_dont_see("sub-budi")
            .assert_dont_see("access_token")
            .assert_dont_see("hrms.access");
    })
    .await;
}

#[laravel::test(app = create)]
async fn flash_toast_is_exposed_after_a_write(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let sari = work_in(&app, &platform, "sub-sari", "maju-jaya").await;
        let budi = work_in(&app, &platform, "sub-budi", "maju-jaya").await;
        page(&app, &budi, "/dashboard").await;
        let id = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap().id;

        app.put(format!("/people/{id}"))
            .with_cookies_from(&sari)
            .from(&format!("/people/{id}/edit"))
            .form([
                ("tenant", tenant_id("maju-jaya")),
                ("roles[]", "employee"),
                ("permissions[]", "employees.view"),
            ])
            .follow_redirects()
            .await
            .assert_ok()
            .assert_inertia()
            .component("people/Index")
            .flash("toast", "Akses diperbarui.")
            .missing("flash")
            .missing("toast");

        // It is shown once.
        page(&app, &sari, "/people").await.missing_flash("toast");
    })
    .await;
}

#[laravel::test(app = create)]
async fn signed_in_pages_are_encrypted_in_history_and_never_stored(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in(&app, &platform, "sub-budi").await;

        for uri in ["/dashboard", "/workspaces", "/profile"] {
            let response = app.get(uri).with_cookies_from(&budi).await;
            response
                .assert_ok()
                .assert_header_contains("cache-control", "no-store")
                .assert_header_contains("cache-control", "private");
            assert!(response.assert_inertia().page().encrypt_history, "{uri}");
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn downloads_still_work_and_are_not_stored(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in(&app, &platform, "sub-budi").await;
        page(&app, &budi, "/dashboard").await;
        grant("sub-budi", "maju-jaya", &["hr_officer"]).await;

        app.get("/employee-exports?format=csv&purpose=Rekap+audit+internal")
            .with_cookies_from(&budi)
            .await
            .assert_ok()
            .assert_header_contains("content-disposition", "attachment")
            .assert_header_contains("cache-control", "no-store");
        app.get("/employee-import-templates")
            .with_cookies_from(&budi)
            .await
            .assert_ok()
            .assert_header_contains("content-disposition", "attachment")
            .assert_header_contains("cache-control", "no-store");
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_welcome_page_clears_the_history_of_a_guest(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let welcome = app.get("/").await;

        welcome.assert_ok();
        let page = welcome.assert_inertia();
        page.component("Welcome");
        assert!(page.page().clear_history);
    })
    .await;
}

fn create_named() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("APP_NAME", "Sistem SDM Contoh")
        .create()
}

#[laravel::test(app = create_named)]
async fn the_app_name_comes_from_config(app: Application) {
    common::in_tenant("maju-jaya", async || {
        app.get("/")
            .await
            .assert_ok()
            .assert_inertia()
            .equals("appName", "Sistem SDM Contoh");
    })
    .await;
}

#[laravel::test(app = create)]
async fn errors_render_the_error_page_with_the_shared_props(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = sign_in(&app, &platform, "sub-budi").await;

        app.get("/employees")
            .with_cookies_from(&budi)
            .await
            .assert_forbidden()
            .assert_inertia()
            .component("Error")
            .equals("error.status", 403)
            .equals("appName", "HRMS")
            .equals("auth.user.name", "Budi Santoso")
            .equals("auth.tenant.slug", "maju-jaya");

        app.get("/halaman-yang-tidak-ada")
            .await
            .assert_not_found()
            .assert_inertia()
            .component("Error")
            .equals("error.status", 404)
            .equals("auth.user", Value::Null);
    })
    .await;
}
