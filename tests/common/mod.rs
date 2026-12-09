#![allow(dead_code)]

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use sso_sas::testing::FakePlatform;

pub fn configure(platform: &FakePlatform) -> ApplicationBuilder {
    app::testing::configure().with_envs(platform.env())
}

/// The application every test starts from. A test serves its own `FakePlatform` inside it.
pub fn create() -> Application {
    configure(&FakePlatform::new()).create()
}

/// Two people at the platform: Sari in two tenants, Budi in one.
pub fn platform() -> FakePlatform {
    let platform = FakePlatform::new();
    platform
        .person("sub-sari", "Sari Wijaya", "sari@example.test")
        .grant(
            "sub-sari",
            vec![sso_tenant("maju-jaya", "admin"), sso_tenant("sentosa", "user")],
        )
        .person("sub-budi", "Budi Santoso", "budi@example.test")
        .grant("sub-budi", vec![sso_tenant("maju-jaya", "user")]);

    platform
}

/// Platform tenants have UUID ids. The tests name them by slug and keep this lookup so that code
/// which keys a tenant by its slug or name instead of its id fails.
pub fn tenant_id(slug: &str) -> &'static str {
    match slug {
        "maju-jaya" => "6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11",
        "sentosa" => "b2e49d7c-51f3-4a86-8c2d-70a1f5e9d322",
        "kencana" => "0d83f6a1-c4b7-4e29-b615-9f2a8d3c7e33",
        other => panic!("`{other}` is not a tenant the tests know"),
    }
}

/// The platform's tenant for a readable slug, with the name a person sees (`Maju Jaya`).
pub fn sso_tenant(slug: &str, app_role: &str) -> sso_sas::Tenant {
    let mut permissions = vec!["hrms.access".to_owned()];
    if app_role == "admin" {
        permissions.push("hrms.manage".to_owned());
    }

    let name = slug
        .split('-')
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect::<Vec<_>>()
        .join(" ");

    sso_sas::Tenant {
        id: tenant_id(slug).to_owned(),
        slug: Some(slug.to_owned()),
        name: Some(name),
        role: "member".to_owned(),
        app_role: Some(app_role.to_owned()),
        permissions,
    }
}

/// The platform tells the application a person's access changed, so the next request asks again.
pub async fn access_changed(app: &Application, platform: &FakePlatform, sub: &str) {
    push_event(
        app,
        &platform.event_token(sub, "access-changed", serde_json::json!({ "tenants": ["changed"] })),
    )
    .await
    .assert_status(202);
}

/// Posts a security event token the way the platform does.
pub async fn push_event(app: &Application, token: &str) -> TestResponse {
    app.post("/api/sso-sas/events")
        .header("content-type", "application/secevent+jwt")
        .body(token.to_owned())
        .await
}

/// Goes to the platform and comes back with its code, the way a browser does.
pub async fn sign_in(app: &Application, platform: &FakePlatform, sub: &str) -> TestResponse {
    let start = app.get("/auth/sso-sas/redirect").await;
    let location = start.header("location").expect("the redirect goes to the platform");
    let state = url::Url::parse(location)
        .unwrap()
        .query_pairs()
        .find(|(name, _)| name == "state")
        .map(|(_, state)| state.into_owned())
        .expect("the redirect carries a state");

    let code = platform.authorize(sub);

    app.get(format!("/auth/sso-sas/callback?code={code}&state={state}"))
        .with_cookies_from(&start)
        .await
}
