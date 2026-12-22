//! What the trail's reader is told of deliveries: that one was made for a correlation id and how it
//! stands. Not what it carried, and not another tenant's.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::delivery_tests::{draft, office};
use crate::domains::integrations::application::ports::Ports as _;
use crate::domains::integrations::domain::Outgoing;
use crate::domains::integrations::domain::repositories::DeliveryRepository as _;
use crate::domains::integrations::{deliver_events, ports, share_figures};
use crate::shared::events::resume_correlation;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant, tenant_id};

#[laravel::test(app = create)]
async fn deliveries_of_one_correlation_id_are_told_without_their_body_oldest_first(app: Application) {
    office(&app, true).await;
    app.travel_to("2026-12-14T03:00:00Z".parse::<Timestamp>().unwrap());

    let (lines, other, none) = in_tenant("maju-jaya", async || {
        let maju = tenant().await;
        resume_correlation("kasus-7");
        assert!(
            deliver_events::enqueue(&ports(), &maju, &draft("kunci-1"))
                .await
                .unwrap()
        );
        assert!(
            deliver_events::enqueue(&ports(), &maju, &draft("kunci-2"))
                .await
                .unwrap()
        );
        resume_correlation("kasus-8");
        assert!(
            deliver_events::enqueue(&ports(), &maju, &draft("kunci-3"))
                .await
                .unwrap()
        );
        let scope = TenantScope::of(&maju);

        (
            share_figures::deliveries_of(&ports(), scope, "kasus-7").await.unwrap(),
            share_figures::deliveries_of(&ports(), scope, "kasus-8").await.unwrap(),
            share_figures::deliveries_of(&ports(), scope, "tak-ada").await.unwrap(),
        )
    })
    .await;

    assert_eq!(lines.len(), 2);
    assert!(none.is_empty());
    assert_eq!(other.len(), 1);
    assert_eq!(lines[0].event_name, "hrms.payroll.cutoff_exported.v1");
    assert_eq!(lines[0].subject, "payroll:2026-12");
    assert_eq!((lines[0].status, lines[0].attempts), ("pending", 0));
    assert!(lines[0].created_at <= lines[1].created_at);
    // What it carried does not leave.
    assert!(!format!("{lines:?}").contains("16250000"));
}

#[laravel::test(app = create)]
async fn another_tenants_delivery_with_the_same_correlation_id_is_not_told(app: Application) {
    office(&app, true).await;

    let (mine, theirs) = in_tenant("maju-jaya", async || {
        let maju = tenant().await;
        let sentosa = create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "sentosa",
        })
        .await
        .unwrap();
        resume_correlation("kasus-9");
        assert!(
            deliver_events::enqueue(&ports(), &maju, &draft("kunci-9"))
                .await
                .unwrap()
        );
        // Written straight for the other tenant, which has no endpoint here.
        let added = ports()
            .deliveries()
            .add(
                TenantScope::of(&sentosa),
                &Outgoing {
                    event_name: "hrms.rahasia.v1".to_owned(),
                    idempotency_key: "kunci-lain".to_owned(),
                    subject: "rahasia:1".to_owned(),
                    body: "{}".to_owned(),
                    correlation_id: Some("kasus-9".to_owned()),
                },
            )
            .await
            .unwrap();
        assert!(added);

        (
            share_figures::deliveries_of(&ports(), TenantScope::of(&maju), "kasus-9")
                .await
                .unwrap(),
            share_figures::deliveries_of(&ports(), TenantScope::of(&sentosa), "kasus-9")
                .await
                .unwrap(),
        )
    })
    .await;

    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].event_name, "hrms.payroll.cutoff_exported.v1");
    assert_eq!(theirs.len(), 1);
    assert_eq!(theirs[0].event_name, "hrms.rahasia.v1");
}
