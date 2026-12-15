use crate::testing::fixtures as common;

use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;
use crate::shared::tenancy::TenantUser;
use crate::shared::tenancy::middleware::resolve_workspace;
use crate::shared::tenancy::workspace::Workspace;
use common::{access_changed, create, platform, sign_in, sso_tenant, tenant_id};
use laravel::auth::Authenticate;
use laravel::prelude::Router;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use sso_sas::Verify;
use sso_sas::testing::FakePlatform;

async fn choose(app: &Application, signed_in: &TestResponse, slug: &str) -> TestResponse {
    app.post("/workspace")
        .with_cookies_from(signed_in)
        .form([("tenant", tenant_id(slug))])
        .await
}

#[laravel::test(app = create)]
async fn one_tenant_is_selected_automatically(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-budi").await;
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("tenant.name", "Maju Jaya")
        .equals("tenant.slug", "maju-jaya");
}

#[laravel::test(app = create)]
async fn several_tenants_ask_which_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/workspaces");

    app.get("/workspaces")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Workspaces")
        .has_count("tenants", 2)
        .contains(
            "tenants",
            serde_json::json!({ "id": tenant_id("sentosa"), "name": "Sentosa", "slug": "sentosa" }),
        );

    choose(&app, &signed_in, "sentosa")
        .await
        .assert_redirect_contains("/dashboard");
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("tenant.name", "Sentosa");

    choose(&app, &signed_in, "maju-jaya").await.assert_redirect();
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_inertia()
        .equals("tenant.name", "Maju Jaya");
}

#[laravel::test(app = create)]
async fn switching_to_a_tenant_without_access_is_forbidden(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-budi").await;

    // Sentosa exists, but only Sari reaches it. Neither the id of a stranger's tenant, the slug of
    // a tenant Budi does reach, nor an invented id gets in.
    choose(&app, &signed_in, "sentosa").await.assert_forbidden();
    app.post("/workspace")
        .with_cookies_from(&signed_in)
        .form([("tenant", "maju-jaya")])
        .await
        .assert_forbidden();
    app.post("/workspace")
        .with_cookies_from(&signed_in)
        .form([("tenant", "00000000-0000-4000-8000-000000000000")])
        .await
        .assert_forbidden();

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_inertia()
        .equals("tenant.name", "Maju Jaya");
}

#[laravel::test(app = create)]
async fn a_guest_cannot_choose_a_tenant(app: Application) {
    app.post("/workspace")
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect_contains("/login");
    app.get("/workspaces").await.assert_redirect_contains("/login");
}

#[laravel::test(app = create)]
async fn a_tenant_removed_from_the_platform_mid_session_falls_back_to_the_picker(
    app: Application,
) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    choose(&app, &signed_in, "sentosa").await.assert_redirect();
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    // Sentosa goes away and another tenant comes in, so there are still several to choose from.
    platform.grant(
        "sub-sari",
        vec![sso_tenant("maju-jaya", "admin"), sso_tenant("kencana", "user")],
    );
    access_changed(&app, &platform, "sub-sari").await;

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/workspaces");
    app.get("/workspaces")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("tenants", 2)
        .missing("tenants.2");

    // The removed tenant cannot be chosen again.
    choose(&app, &signed_in, "sentosa").await.assert_forbidden();
    assert_eq!(Tenant::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = create)]
async fn when_one_tenant_is_left_the_picker_comes_first_and_then_it_is_used(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    choose(&app, &signed_in, "sentosa").await.assert_redirect();
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    platform.grant("sub-sari", vec![sso_tenant("maju-jaya", "admin")]);
    access_changed(&app, &platform, "sub-sari").await;

    // The request in flight never runs in the tenant that is left: the person has to see the change.
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/workspaces");
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("tenant.name", "Maju Jaya");
}

/// A route that writes, as the employee forms will: it must never run in a tenant the person did
/// not choose.
fn probe_routes(route: &mut Router) {
    async fn probe(workspace: Workspace) -> String {
        workspace.tenant.name
    }

    route.middleware((Authenticate, Verify::<User>::new())).group(|route| {
        route.middleware(resolve_workspace).group(|route| {
            route.post("/probe", probe);
        });
    });
}

#[laravel::test(app = create_with_probe)]
async fn a_write_in_flight_when_the_tenant_is_removed_is_not_processed_in_the_tenant_left(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    choose(&app, &signed_in, "sentosa").await.assert_redirect();
    app.post("/probe")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_see("Sentosa");

    platform.grant("sub-sari", vec![sso_tenant("maju-jaya", "admin")]);
    access_changed(&app, &platform, "sub-sari").await;

    let late = app.post("/probe").with_cookies_from(&signed_in).await;
    late.assert_redirect_contains("/workspaces");
    late.assert_dont_see("Maju Jaya");
}

fn create_with_probe() -> Application {
    common::configure(&FakePlatform::new())
        .with_routing(|routing, _| {
            routing.web(probe_routes);
        })
        .create()
}

#[laravel::test(app = create)]
async fn first_visit_creates_the_tenant_and_membership_rows(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-budi").await;
    assert_eq!(Tenant::query().count().await?, 0);

    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")))
        .await?
        .expect("the tenant is created under the platform's id");
    assert_eq!(tenant.name, "Maju Jaya");
    assert_eq!(tenant.slug.as_deref(), Some("maju-jaya"));
    let budi = User::first_where(User::sub.eq("sub-budi")).await?.unwrap();
    assert_eq!(TenantUser::query().count().await?, 1);
    let membership = TenantUser::first_where(TenantUser::user_id.eq(budi.id)).await?.unwrap();
    assert_eq!(membership.tenant_id, tenant.id);

    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    assert_eq!(Tenant::query().count().await?, 1);
    assert_eq!(TenantUser::query().count().await?, 1);

    // Someone else in the same tenant joins it without a second tenant row.
    let other = sign_in(&app, &platform, "sub-sari").await;
    choose(&app, &other, "maju-jaya").await.assert_redirect();
    app.get("/dashboard").with_cookies_from(&other).await.assert_ok();
    assert_eq!(Tenant::query().count().await?, 1);
    assert_eq!(TenantUser::query().count().await?, 2);

    Ok(())
}

#[laravel::test(app = create)]
async fn the_local_tenant_follows_the_platform_name(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    let mut renamed = sso_tenant("maju-jaya", "user");
    renamed.name = Some("Maju Jaya Group".to_owned());
    platform.grant("sub-budi", vec![renamed]);
    access_changed(&app, &platform, "sub-budi").await;

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_inertia()
        .equals("tenant.name", "Maju Jaya Group");
    assert_eq!(Tenant::query().count().await?, 1);
    assert_eq!(Tenant::query().first().await?.unwrap().name, "Maju Jaya Group");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_person_without_any_tenant_sees_an_explanation(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    // The session lasts until the platform says otherwise, and asking again finds no tenant.
    platform.grant("sub-budi", vec![]);
    access_changed(&app, &platform, "sub-budi").await;

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/workspaces");
    app.get("/workspaces")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Workspaces")
        .has_count("tenants", 0);
    choose(&app, &signed_in, "maju-jaya").await.assert_forbidden();

    Ok(())
}
