//! How long the other approval queues may wait, and who may say so.

use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, SELF};
use crate::testing::fixtures::{create, platform};

async fn limits(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/approvals", "limits").await
}

async fn keeper(app: &Application, platform: &FakePlatform) -> Person {
    Person::with(
        app,
        platform,
        "sub-sari",
        &[permission::SELF_VIEW, permission::EMPLOYEES_SENSITIVE],
    )
    .await
}

#[laravel::test(app = create)]
async fn a_limit_is_kept_by_whoever_decides_that_queue(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = keeper(&app, &platform).await;
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;

    assert!(limits(&app, &budi).await.is_empty());
    budi.put(
        &app,
        "/approval-limits",
        json!({ "queue": "profile_change", "hours": 24 }),
    )
    .await
    .assert_forbidden();
    assert_eq!(
        limits(&app, &hr).await,
        [json!({ "queue": "profile_change", "hours": null })]
    );
    hr.put(&app, "/approval-limits", json!({ "queue": "correction", "hours": 24 }))
        .await
        .assert_forbidden();
    for wrong in [
        json!({ "queue": "profile_change", "hours": 0 }),
        json!({ "queue": "profile_change", "hours": 721 }),
    ] {
        hr.put(&app, "/approval-limits", wrong)
            .await
            .assert_redirect_back_with_errors(&["hours"]);
    }
    hr.put(&app, "/approval-limits", json!({ "queue": "leave", "hours": 24 }))
        .await
        .assert_redirect_back_with_errors(&["queue"]);

    hr.put(
        &app,
        "/approval-limits",
        json!({ "queue": "profile_change", "hours": 24 }),
    )
    .await
    .assert_redirect_back_without_errors();
    assert_eq!(limits(&app, &hr).await[0]["hours"], 24);

    hr.put(&app, "/approval-limits", json!({ "queue": "profile_change" }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(limits(&app, &hr).await[0]["hours"], Value::Null);
}
