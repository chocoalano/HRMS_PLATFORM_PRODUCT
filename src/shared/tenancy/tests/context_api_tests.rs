//! `GET /api/v1/hrms/context`: who an access token is, which organization it works in, and what it
//! may do there, all decided by the server.

use laravel::http::client::{self, HttpFake, Request};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::User;
use crate::testing::fixtures::{create, renamed, sso_tenant, tenant_id};

const CONTEXT: &str = "/api/v1/hrms/context";
const TOKEN: &str = "an-access-token";

fn claims(tenants: Vec<sso_sas::Tenant>) -> Value {
    json!({
        "sub": "sub-api",
        "aud": FakePlatform::CLIENT_ID,
        "name": "Ayu Lestari",
        "email": "ayu@example.test",
        "email_verified": true,
        "tenants": tenants,
    })
}

/// The platform, answering userinfo for `TOKEN` alone.
fn platform_says(claims: Value) -> HttpFake {
    client::fake().with("sso.example.test/api/oauth/userinfo", move |request: &Request| {
        if request.has_header("authorization", &format!("Bearer {TOKEN}")) {
            client::response().json(claims.clone())
        } else {
            client::response().status(401).json(json!({ "error": "invalid_token" }))
        }
    })
}

async fn ask(app: &Application) -> TestResponse {
    app.get(CONTEXT).token(TOKEN).await
}

fn refused(response: &TestResponse, status: u16, code: &str) {
    response
        .assert_status(status)
        .assert_header_contains("cache-control", "no-store")
        .assert_json(json!({ "error": { "code": code } }));
}

#[laravel::test(app = create)]
async fn a_token_answers_with_the_person_the_organization_and_their_permissions(app: Application) {
    let _fake = platform_says(claims(vec![sso_tenant("maju-jaya", "user")]));

    let response = ask(&app).await;

    response
        .assert_ok()
        .assert_header_contains("cache-control", "no-store")
        .assert_header_present("x-correlation-id")
        .assert_json(json!({
            "sub": "sub-api",
            "tenant": { "public_id": tenant_id("maju-jaya"), "name": "Maju Jaya", "time_zone": "Asia/Jakarta" },
            "app_role": "user",
            "permissions": ["self.view", "self.update"],
        }));
}

#[laravel::test(app = create)]
async fn a_platform_administrator_of_hrms_may_also_manage_permissions(app: Application) {
    let _fake = platform_says(claims(vec![sso_tenant("maju-jaya", "admin")]));

    let response = ask(&app).await;

    response.assert_ok().assert_json_path("app_role", "admin");
    let permissions = response.json()["permissions"].clone();
    assert!(permissions.as_array().unwrap().contains(&json!("permissions.manage")));
}

#[laravel::test(app = create)]
async fn a_token_the_platform_does_not_vouch_for_is_refused(app: Application) {
    let mut for_another_application = claims(vec![sso_tenant("maju-jaya", "user")]);
    for_another_application["aud"] = json!("another-client");
    let fake = platform_says(for_another_application);

    refused(&app.get(CONTEXT).await, 401, "unauthenticated");
    refused(&app.get(CONTEXT).token("made-up").await, 401, "unauthenticated");
    refused(&ask(&app).await, 401, "unauthenticated");
    // Without a token there is nothing to ask about.
    fake.assert_sent_count(2);
}

#[laravel::test(app = create)]
async fn the_organization_is_never_chosen_by_the_caller(app: Application) {
    let _fake = platform_says(claims(vec![sso_tenant("maju-jaya", "user")]));

    app.get(format!("{CONTEXT}?tenant={}", tenant_id("sentosa")))
        .token(TOKEN)
        .header("x-tenant-id", tenant_id("sentosa"))
        .await
        .assert_ok()
        .assert_json_path("tenant.public_id", tenant_id("maju-jaya"));
}

#[laravel::test(app = create)]
async fn a_token_of_several_organizations_is_refused(app: Application) {
    let _fake = platform_says(claims(vec![
        sso_tenant("maju-jaya", "user"),
        sso_tenant("sentosa", "user"),
    ]));

    refused(&ask(&app).await, 409, "multiple_tenants");
}

#[laravel::test(app = create)]
async fn a_token_of_no_organization_is_refused(app: Application) {
    let _fake = platform_says(claims(Vec::new()));

    refused(&ask(&app).await, 403, "no_tenant");
}

#[laravel::test(app = create)]
async fn a_platform_that_cannot_answer_is_not_taken_for_a_yes(app: Application) {
    let _fake = client::fake().with("sso.example.test/api/oauth/userinfo", 500);

    refused(&ask(&app).await, 503, "platform_unavailable");
}

#[laravel::test(app = create)]
async fn an_organization_without_a_ready_database_answers_not_ready(app: Application) {
    let mut unprovisioned = sso_tenant("maju-jaya", "user");
    unprovisioned.id = "9f0e1d2c-3b4a-4958-8766-554433221100".to_owned();
    let _fake = platform_says(claims(vec![unprovisioned]));

    refused(&ask(&app).await, 503, "tenant_not_ready");
}

#[laravel::test(app = create)]
async fn a_suspended_account_is_refused_and_the_error_names_the_request(app: Application) {
    let _fake = platform_says(claims(vec![sso_tenant("maju-jaya", "user")]));
    ask(&app).await.assert_ok();
    update!(User::query().filter(User::sub.eq("sub-api")) { suspended: true })
        .await
        .unwrap();

    let response = app
        .get(CONTEXT)
        .token(TOKEN)
        .header("x-correlation-id", "call-42")
        .await;

    refused(&response, 403, "forbidden");
    response
        .assert_header("x-correlation-id", "call-42")
        .assert_json_path("correlation_id", "call-42");
}

fn said(response: &TestResponse) -> String {
    response.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[laravel::test(app = renamed)]
async fn the_refusal_of_a_token_without_an_organization_names_the_application_as_configured(app: Application) {
    let _fake = platform_says(claims(Vec::new()));

    let response = ask(&app).await;

    response.assert_status(403);
    assert!(
        said(&response).contains("Acme") && !said(&response).contains("HRMS"),
        "{}",
        said(&response)
    );
}

#[laravel::test(app = renamed)]
async fn the_refusal_of_a_suspended_account_names_the_application_as_configured(app: Application) {
    let _fake = platform_says(claims(vec![sso_tenant("maju-jaya", "user")]));
    ask(&app).await.assert_ok();
    update!(User::query().filter(User::sub.eq("sub-api")) { suspended: true })
        .await
        .unwrap();

    let response = ask(&app).await;

    response.assert_status(403);
    assert!(
        said(&response).contains("Acme") && !said(&response).contains("HRMS"),
        "{}",
        said(&response)
    );
}
