//! The envelope of an event (spec version 1), and what `publish` writes for it.

use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::shared::events::{self, Envelope, OutboxEvent, SPEC_VERSION, version_of};
use crate::shared::tenancy::Tenant;
use crate::testing::fixtures::{create, in_tenant, tenant_id};

const SLUG: &str = "maju-jaya";

async fn tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id(SLUG)),
        create!(Tenant { name: SLUG, .. }),
    )
    .await
    .unwrap()
}

async fn rows() -> Vec<OutboxEvent> {
    OutboxEvent::query()
        .order_by(OutboxEvent::id.asc())
        .get()
        .await
        .unwrap()
}

#[test]
fn version_is_parsed_from_the_name_suffix() {
    assert_eq!(version_of("hrms.timeoff.approved.v1"), Some(1));
    assert_eq!(version_of("hrms.timeoff.approved.v2"), Some(2));
    assert_eq!(version_of("hrms.timeoff.approved.v12"), Some(12));
    assert_eq!(version_of("hrms.payroll.cutoff.v4"), Some(4));
}

#[test]
fn a_name_without_a_version_has_none() {
    for name in [
        "hrms.timeoff.approved",
        "hrms.timeoff.approved.v",
        "hrms.timeoff.approved.v0",
        "hrms.timeoff.approved.v01",
        "hrms.timeoff.approved.vx",
        "hrms.timeoff.approved.v1.0",
        "hrms.timeoff.approved.1",
        "hrms.timeoff.approved.v-1",
        "hrms.timeoff.approved.v99999999999",
        "timeoff.approved.v1",
        "v1",
        ".v1",
        "hrms..v1",
        "",
    ] {
        assert_eq!(version_of(name), None, "{name:?}");
    }
}

#[laravel::test(app = create)]
async fn envelope_has_spec_version_name_version_tenant_causation_and_keeps_the_old_fields(_app: Application) {
    let (event, sent) = in_tenant(SLUG, async || {
        laravel::context::add("causation_id", "request-1".to_owned());
        events::publish(
            &tenant().await,
            None,
            "hrms.employee.created.v1",
            "E-001",
            json!({ "employee_number": "E-001" }),
        )
        .await
        .unwrap();
        let event = rows().await.remove(0);
        let sent = Envelope::of(&event).to_json();

        (event, sent)
    })
    .await;

    let mut keys: Vec<_> = sent.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "actor_sub",
            "causation_id",
            "correlation_id",
            "event_id",
            "name",
            "occurred_at",
            "payload",
            "schema",
            "spec_version",
            "subject",
            "tenant_id",
            "version"
        ]
    );
    assert_eq!(SPEC_VERSION, "1");
    assert_eq!(sent["spec_version"], "1");
    assert_eq!(sent["version"], 1);
    assert_eq!(sent["schema"], "urn:hrms:event:hrms.employee.created.v1");
    assert_eq!(sent["causation_id"], "request-1");
    // What a receiver reads today, exactly as the relay has always said it.
    assert_eq!(sent["event_id"], json!(event.event_id));
    assert_eq!(sent["name"], "hrms.employee.created.v1");
    assert_eq!(sent["tenant_id"], json!(tenant_id(SLUG)));
    assert_eq!(sent["subject"], "E-001");
    assert_eq!(sent["occurred_at"], json!(event.occurred_at.to_string()));
    assert_eq!(sent["correlation_id"], json!(event.correlation_id));
    assert_eq!(sent["actor_sub"], Value::Null);
    assert_eq!(sent["payload"], json!({ "employee_number": "E-001" }));
}

#[laravel::test(app = create)]
async fn publish_writes_the_version_and_the_request_behind_the_event(_app: Application) {
    let (inside, outside, own_id) = in_tenant(SLUG, async || {
        let tenant = tenant().await;
        events::publish(&tenant, None, "hrms.employee.updated.v1", "E-001", json!({}))
            .await
            .unwrap();
        laravel::context::add("causation_id", "request-2".to_owned());
        events::publish(&tenant, None, "hrms.payroll.cutoff.v3", "E-002", json!({}))
            .await
            .unwrap();
        let mut all = rows().await;
        let second = all.remove(1);

        (second, all.remove(0), tenant.id)
    })
    .await;

    assert_eq!(
        (inside.event_version, inside.causation_id.as_deref()),
        (Some(3), Some("request-2"))
    );
    assert_eq!((outside.event_version, outside.causation_id), (Some(1), None));
    assert_eq!((inside.tenant_id, outside.tenant_id), (own_id, own_id));
}

#[laravel::test(app = create)]
async fn a_name_without_a_version_is_refused_and_leaves_nothing(_app: Application) {
    let left = in_tenant(SLUG, async || {
        let tenant = tenant().await;
        for name in [
            "hrms.employee.created",
            "employee.created.v1",
            "hrms.employee.created.v0",
        ] {
            assert!(
                events::publish(&tenant, None, name, "E-001", json!({})).await.is_err(),
                "{name}"
            );
        }

        rows().await.len()
    })
    .await;

    assert_eq!(left, 0);
}

#[laravel::test(app = create)]
async fn a_row_written_before_the_envelope_reads_its_version_from_its_name(_app: Application) {
    let envelope = in_tenant(SLUG, async || {
        let tenant = tenant().await;
        let old = create!(OutboxEvent {
            event_id: "5f0e3f1e-0000-4000-8000-000000000001".to_owned(),
            tenant_id: tenant.id,
            tenant_public_id: tenant.sso_tenant_id.clone(),
            name: "hrms.employee.updated.v2".to_owned(),
            subject: "E-009".to_owned(),
            payload: laravel::db::Json(json!({ "employee_id": 9 })),
        })
        .await
        .unwrap();
        assert_eq!((old.event_version, old.causation_id.clone()), (None, None));

        Envelope::of(&old)
    })
    .await;

    assert_eq!(envelope.version, 2);
    assert_eq!(envelope.causation_id, None);
    assert_eq!(envelope.to_json()["version"], 2);
}

#[laravel::test(app = create)]
async fn an_event_is_kept_or_lost_with_the_transaction_that_made_it(_app: Application) {
    let (lost, kept) = in_tenant(SLUG, async || {
        let tenant = tenant().await;
        let failed = laravel::db::transaction(async |_| {
            events::publish(&tenant, None, "hrms.employee.created.v1", "E-001", json!({})).await?;

            Err::<(), laravel::Error>(laravel::Error::msg("the change failed after the event"))
        })
        .await;
        assert!(failed.is_err());
        let lost = rows().await.len();
        laravel::db::transaction(async |_| {
            events::publish(&tenant, None, "hrms.employee.created.v1", "E-002", json!({})).await
        })
        .await
        .unwrap();

        (lost, rows().await.len())
    })
    .await;

    assert_eq!((lost, kept), (0, 1));
}
