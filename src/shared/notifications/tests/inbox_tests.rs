//! What waits for each person, and that only they can read it.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;

use crate::shared::notifications::{self, InAppNotification, Notice};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{self as common, create, platform, sign_in, tenant_id};

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "maju-jaya", .. }),
    )
    .await
    .unwrap()
}

async fn waiting_for(sub: &str, key: &str) -> u64 {
    common::in_tenant("maju-jaya", async || {
        let tenant = local_tenant().await;
        let notice = Notice {
            key,
            title: "Kontrak berakhir",
            link: Some("/employees/1"),
        };
        notifications::deliver(&tenant, sub, &notice).await.unwrap();
        notifications::deliver(&tenant, sub, &notice).await.unwrap();

        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub) & InAppNotification::key.eq(key))
            .sole()
            .await
            .unwrap()
            .id
    })
    .await
}

async fn unread(app: &Application, cookies: &TestResponse) -> Value {
    let page = app.get("/notifications").with_cookies_from(cookies).await;
    page.assert_ok();
    let mut seen = Value::Null;
    page.assert_inertia().satisfies("auth", |auth: Value| {
        seen = auth["unread"].clone();
        true
    });

    seen
}

fn act(app: &Application, cookies: &TestResponse, method: &str, url: &str) -> TestRequest {
    let request = match method {
        "put" => app.put(url),
        _ => app.post(url),
    };

    request
        .with_cookies_from(cookies)
        .from("/notifications")
        .form([("tenant", tenant_id("maju-jaya"))])
}

#[laravel::test(app = create)]
async fn a_person_reads_their_own_and_nobody_elses(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let cookies = sign_in(&app, &platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    let first = waiting_for("sub-budi", "a").await;
    waiting_for("sub-budi", "b").await;
    let theirs = waiting_for("sub-sari", "a").await;
    assert_eq!(unread(&app, &cookies).await, 2);

    act(&app, &cookies, "put", &format!("/notifications/{theirs}"))
        .await
        .assert_not_found();
    act(&app, &cookies, "put", &format!("/notifications/{first}"))
        .await
        .assert_redirect();
    assert_eq!(unread(&app, &cookies).await, 1);

    act(&app, &cookies, "post", "/notification-reads")
        .await
        .assert_redirect();
    assert_eq!(unread(&app, &cookies).await, 0);
    let still = common::in_tenant("maju-jaya", async || {
        InAppNotification::find_or_fail(theirs).await.unwrap().read_at
    })
    .await;
    assert!(still.is_none());
}
