//! The use cases without the pages: saving an endpoint, and a failure that reaches the domain a
//! delivery was for only when the last try has failed.

use laravel::testing::prelude::*;

use super::delivery_tests::{RECEIVER, SECRET, enqueue, office, receiver, run_after};
use crate::domains::integrations::{EndpointCommand, IntegrationRefusal, manage_endpoint, ports_with};
use crate::shared::auth::User;
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant};
use laravel::http::client;

#[laravel::test(app = create)]
async fn in_production_an_address_inside_the_network_cannot_be_saved(app: Application) {
    office(&app, true).await;

    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let actor = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        for url in [
            "https://127.0.0.1/hook",
            "https://localhost/hook",
            "https://169.254.169.254/x",
            "https://10.1.2.3/x",
            "https://intern/x",
            "https://db.internal/x",
        ] {
            let command = EndpointCommand {
                url: url.to_owned(),
                signing_secret: Some(SECRET.to_owned()),
                active: true,
            };
            let saved = manage_endpoint::save(&ports_with(true), &tenant, &actor, command)
                .await
                .unwrap();
            assert!(matches!(saved, Err(IntegrationRefusal::BadUrl(_))), "{url}");
        }
        let command = EndpointCommand {
            url: RECEIVER.to_owned(),
            signing_secret: None,
            active: true,
        };
        assert!(
            manage_endpoint::save(&ports_with(true), &tenant, &actor, command)
                .await
                .unwrap()
                .is_ok()
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_delivery_that_nobody_is_waiting_for_still_ends_without_harm(app: Application) {
    // The registered outcome belongs to payroll, which knows no such key: the queue just keeps it.
    office(&app, true).await;
    let _fake = receiver(client::sequence().when_empty(client::response().status(500)));
    enqueue("tanpa-periode").await;
    run_after(&app, 0).await;
    for wait in [1, 5, 30, 120, 720] {
        let done = run_after(&app, wait).await;
        assert_eq!(done.accepted, 0);
    }
    assert_eq!(super::delivery_tests::delivery("tanpa-periode").await.attempts, 6);
}
