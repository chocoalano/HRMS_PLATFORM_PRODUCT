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

pub fn sso_tenant(id: &str, app_role: &str) -> sso_sas::Tenant {
    let mut permissions = vec!["hrms.access".to_owned()];
    if app_role == "admin" {
        permissions.push("hrms.manage".to_owned());
    }

    sso_sas::Tenant {
        id: id.to_owned(),
        slug: Some(id.to_owned()),
        name: Some(id.to_owned()),
        role: "member".to_owned(),
        app_role: Some(app_role.to_owned()),
        permissions,
    }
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
