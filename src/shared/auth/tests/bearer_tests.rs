//! Which tokens the API takes: those issued to this application, or to its phone application.

use laravel::http::client::{self, HttpFake};
use laravel::testing::prelude::*;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use crate::testing::fixtures::{configure, create, sso_tenant};

const PHONE: &str = "ess-mobile";

fn with_phone_client() -> Application {
    configure(&FakePlatform::new())
        .with_envs([("SSO_MOBILE_CLIENT_ID", PHONE)])
        .create()
}

/// The platform, vouching for any token as issued to `audience`.
fn issued_to(audience: &str) -> HttpFake {
    client::fake().with(
        "sso.example.test/api/oauth/userinfo",
        client::response().json(json!({
            "sub": "sub-budi",
            "aud": audience,
            "name": "Budi Santoso",
            "email": "budi@example.test",
            "email_verified": true,
            "tenants": vec![sso_tenant("maju-jaya", "user")],
        })),
    )
}

async fn context(app: &Application) -> u16 {
    app.get("/api/v1/hrms/context")
        .token("a-token")
        .header("accept", "application/json")
        .await
        .status()
        .as_u16()
}

#[laravel::test(app = with_phone_client)]
async fn the_phone_applications_token_is_taken_and_no_other(app: Application) {
    let phone = issued_to(PHONE);
    assert_eq!(context(&app).await, 200);
    drop(phone);

    let _other = issued_to("portal-lain");
    assert_eq!(context(&app).await, 401);
}

#[laravel::test(app = create)]
async fn without_a_phone_client_only_this_applications_tokens_count(app: Application) {
    let _phone = issued_to(PHONE);

    assert_eq!(context(&app).await, 401);
}
