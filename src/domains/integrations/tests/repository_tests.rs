//! What the tables keep: one delivery for a key, one taker for a try, and what may still be called off.

use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

use super::delivery_tests::{RECEIVER, SECRET, draft, office};
use crate::domains::integrations::application::ports::Ports;
use crate::domains::integrations::domain::repositories::{DeliveryRepository, EndpointRepository};
use crate::domains::integrations::{DeliveryStatus, deliver_events, ports};
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant};

#[laravel::test(app = create)]
async fn a_try_has_one_taker_and_a_key_has_one_delivery(app: Application) {
    office(&app, true).await;
    let now = laravel::now().timestamp();

    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        let ports = ports();
        let deliveries = ports.deliveries();
        assert!(
            deliver_events::enqueue(&ports, &tenant().await, &draft("k-1"))
                .await
                .unwrap()
        );
        assert!(
            !deliver_events::enqueue(&ports, &tenant().await, &draft("k-1"))
                .await
                .unwrap()
        );
        let id = deliveries.due(scope, now, 10).await.unwrap()[0];

        let (first, second) = (
            deliveries.claim(scope, id, now, now + 5.minutes()).await.unwrap(),
            deliveries.claim(scope, id, now, now + 5.minutes()).await.unwrap(),
        );
        assert_eq!(first.map(|taken| taken.attempts), Some(1));
        assert!(second.is_none(), "taken twice");
        // Held, so it is not due even though no outcome was written; once the hold is over it is again.
        assert!(deliveries.due(scope, now + 1.minutes(), 10).await.unwrap().is_empty());
        assert_eq!(deliveries.due(scope, now + 6.minutes(), 10).await.unwrap(), vec![id]);
    })
    .await;
}

#[laravel::test(app = create)]
async fn only_what_waits_or_failed_can_be_called_off_and_only_a_failed_one_sent_again(app: Application) {
    office(&app, true).await;
    let now = laravel::now().timestamp();

    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        let ports = ports();
        let deliveries = ports.deliveries();
        deliver_events::enqueue(&ports, &tenant().await, &draft("k-1"))
            .await
            .unwrap();
        deliver_events::enqueue(&ports, &tenant().await, &draft("k-2"))
            .await
            .unwrap();
        let one = deliveries.by_key(scope, "k-1").await.unwrap().unwrap();
        let two = deliveries.by_key(scope, "k-2").await.unwrap().unwrap();

        assert!(
            !deliveries.requeue(scope, one.id, now).await.unwrap(),
            "pending is not sent again"
        );
        deliveries.accepted(scope, one.id, now, 200, None).await.unwrap();
        assert!(
            !deliveries.cancel(scope, "k-1").await.unwrap(),
            "what arrived is not called off"
        );
        assert!(deliveries.cancel(scope, "k-2").await.unwrap());
        assert_eq!(
            deliveries.by_key(scope, "k-2").await.unwrap().unwrap().status,
            DeliveryStatus::Cancelled
        );
        assert!(deliveries.due(scope, now + 10.minutes(), 10).await.unwrap().is_empty());
        assert!(!deliveries.cancel(scope, "k-unknown").await.unwrap());
        assert_eq!(
            (
                deliveries.count(scope, DeliveryStatus::Accepted).await.unwrap(),
                deliveries.count(scope, DeliveryStatus::Pending).await.unwrap()
            ),
            (1, 0)
        );
        assert_ne!(one.id, two.id);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_tenants_endpoint_is_its_own(app: Application) {
    office(&app, true).await;
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());

    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        let target = ports().endpoints().target(scope, true).await.unwrap().unwrap();
        assert_eq!((target.url.as_str(), target.secret.as_str()), (RECEIVER, SECRET));
        // Another tenant's id finds nothing here.
        let other = TenantScope::of(&crate::shared::tenancy::Tenant {
            id: 9999,
            ..tenant().await
        });
        assert!(ports().endpoints().target(other, false).await.unwrap().is_none());
        assert!(ports().endpoints().endpoint(other).await.unwrap().is_none());
    })
    .await;
}

/// Reopening a period calls a delivery off while its try is still out. How that try ends must not
/// bring the superseded payload back where a person can send it again.
#[laravel::test(app = create)]
async fn a_delivery_called_off_during_its_try_stays_called_off(app: Application) {
    office(&app, true).await;
    let now = laravel::now().timestamp();

    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        let ports = ports();
        let deliveries = ports.deliveries();
        for key in ["k-1", "k-2"] {
            deliver_events::enqueue(&ports, &tenant().await, &draft(key))
                .await
                .unwrap();
        }
        for (key, id) in ["k-1", "k-2"]
            .into_iter()
            .zip(deliveries.due(scope, now, 10).await.unwrap())
        {
            deliveries.claim(scope, id, now, now + 5.minutes()).await.unwrap();
            assert!(deliveries.cancel(scope, key).await.unwrap());
            if key == "k-1" {
                deliveries
                    .give_up(scope, id, now, Some(500), None, "gagal")
                    .await
                    .unwrap();
            } else {
                deliveries
                    .retry_at(scope, id, now, Some(500), None, "gagal")
                    .await
                    .unwrap();
            }
            let kept = deliver_events::delivery_of(&ports, scope, key).await.unwrap().unwrap();
            assert_eq!(kept.status, DeliveryStatus::Cancelled, "{key}");
            assert_eq!(kept.next_attempt_at, None, "{key}");
        }
    })
    .await;
}
