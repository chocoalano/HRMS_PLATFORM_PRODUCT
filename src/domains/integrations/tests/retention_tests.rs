//! What the integrations let go of once it is over and old: only what is finished, only after its
//! time, only in the tenant that is in use, and never the audit trail.

use std::sync::atomic::{AtomicU64, Ordering};

use laravel::db::Json;
use laravel::model::create as insert;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

use super::subscription_tests::{URL_A, audits, office, person, register};
use crate::domains::integrations::domain::retention::{
    Cutoffs, DEAD_LETTER_ACTION_DAYS, INBOX_EVENT_DAYS, RECONCILIATION_REACH_DAYS, RECONCILIATION_RUN_DAYS,
    RESOLVED_INCIDENT_DAYS, WEBHOOK_DELIVERY_DAYS,
};
use crate::domains::integrations::infrastructure::records::{
    InboxEventRow, ReconciliationRunRow, SupportIncidentRow, SupportSlaTargetRow, WebhookDeliveryRow,
};
use crate::domains::integrations::{
    Purged, Source, dead_letter_ports, manage_dead_letters, purge_old, retention_ports,
};
use crate::shared::events::{DeadLetterAction, Discard, OUTBOX, record_discard};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant, tenant_id};

fn now() -> Timestamp {
    laravel::now().timestamp()
}

fn days_ago(days: i64) -> Timestamp {
    now() - (days * 24).hours()
}

#[test]
fn the_figures_the_owner_chose_are_the_ones_in_the_code() {
    assert_eq!(WEBHOOK_DELIVERY_DAYS, 90);
    assert_eq!(INBOX_EVENT_DAYS, 90);
    assert_eq!(DEAD_LETTER_ACTION_DAYS, 90);
    assert_eq!(RECONCILIATION_RUN_DAYS, 180);
    assert_eq!(RESOLVED_INCIDENT_DAYS, 2 * 365);
    // A reconciliation looks back a day less than deliveries are kept.
    assert_eq!(RECONCILIATION_REACH_DAYS, 89);
}

#[test]
fn the_cutoffs_are_counted_back_from_the_moment_given() {
    let at: Timestamp = "2027-06-30T12:00:00Z".parse().unwrap();
    let cutoffs = Cutoffs::at(at);

    assert_eq!(cutoffs.webhook_deliveries, at - (90 * 24).hours());
    assert_eq!(cutoffs.inbox_events, at - (90 * 24).hours());
    assert_eq!(cutoffs.dead_letter_actions, at - (90 * 24).hours());
    assert_eq!(cutoffs.reconciliation_runs, at - (180 * 24).hours());
    assert_eq!(cutoffs.resolved_incidents, at - (730 * 24).hours());
}

async fn here<T>(work: impl AsyncFnOnce(Tenant) -> T) -> T {
    in_tenant("maju-jaya", async || work(tenant().await).await).await
}

async fn purge() -> Purged {
    here(async |tenant| purge_old::purge(&retention_ports(), &tenant, now()).await.unwrap()).await
}

async fn delivery(owner: u64, subscription: u64, label: &str, status: &str, accepted: Option<i64>, touched: i64) {
    insert!(WebhookDeliveryRow {
        tenant_id: owner,
        subscription_id: subscription,
        event_id: label.to_owned(),
        event_name: "hrms.employee.created.v1".to_owned(),
        body: "{}".to_owned(),
        status: status.to_owned(),
        attempts: 1,
        resends: 0,
        accepted_at: accepted.map(days_ago),
        created_at: days_ago(400),
        updated_at: days_ago(touched),
    })
    .await
    .unwrap();
}

async fn inbox(owner: u64, label: &str, status: &str, processed: Option<i64>, touched: i64) {
    insert!(InboxEventRow {
        tenant_id: owner,
        consumer: "esign".to_owned(),
        provider: "esign".to_owned(),
        event_id: label.to_owned(),
        status: status.to_owned(),
        attempts: 1,
        payload: "{}".to_owned(),
        received_at: days_ago(400),
        processed_at: processed.map(days_ago),
        created_at: days_ago(400),
        updated_at: days_ago(touched),
    })
    .await
    .unwrap();
}

async fn run_of(owner: u64, label: &str, age: i64) {
    insert!(ReconciliationRunRow {
        tenant_id: owner,
        kind: "internal".to_owned(),
        subscription_id: None,
        window_from: days_ago(age + 1),
        window_to: days_ago(age),
        operator_sub: label.to_owned(),
        published: 1,
        received: None,
        matched: 1,
        missing: 0,
        unknown: 0,
        duplicates: 0,
        orphans: 0,
        recreated: 0,
        missing_ids: Json(vec![]),
        unknown_ids: Json(vec![]),
        redelivered: 0,
        created_at: days_ago(age),
        updated_at: days_ago(age),
    })
    .await
    .unwrap();
}

async fn incident(owner: u64, label: &str, status: &str, resolved: Option<i64>) {
    insert!(SupportIncidentRow {
        tenant_id: owner,
        kind: "manual".to_owned(),
        severity: "S3".to_owned(),
        title: label.to_owned(),
        status: status.to_owned(),
        opened_at: days_ago(1000),
        resolved_at: resolved.map(days_ago),
        created_at: days_ago(1000),
        updated_at: days_ago(1000),
    })
    .await
    .unwrap();
}

async fn action(owner: u64, label: &str, source: &str, age: i64) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    insert!(DeadLetterAction {
        tenant_id: owner,
        source: source.to_owned(),
        item_id: NEXT.fetch_add(1, Ordering::SeqCst),
        reference: label.to_owned(),
        reason: "Sudah tidak dipakai".to_owned(),
        actor_sub: "sub-sari".to_owned(),
        created_at: days_ago(age),
        updated_at: days_ago(age),
    })
    .await
    .unwrap();
}

/// What is left of each table, by the label the rows were written under.
#[derive(Debug, PartialEq, Eq)]
struct Left {
    deliveries: Vec<String>,
    inbox: Vec<String>,
    actions: Vec<String>,
    runs: Vec<String>,
    incidents: Vec<String>,
}

fn sorted(mut labels: Vec<String>) -> Vec<String> {
    labels.sort();
    labels
}

async fn left(owner: u64) -> Left {
    Left {
        deliveries: sorted(
            WebhookDeliveryRow::query()
                .filter(WebhookDeliveryRow::tenant_id.eq(owner))
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|row| row.event_id)
                .collect(),
        ),
        inbox: sorted(
            InboxEventRow::query()
                .filter(InboxEventRow::tenant_id.eq(owner))
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|row| row.event_id)
                .collect(),
        ),
        actions: sorted(
            DeadLetterAction::query()
                .filter(DeadLetterAction::tenant_id.eq(owner))
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|row| row.reference)
                .collect(),
        ),
        runs: sorted(
            ReconciliationRunRow::query()
                .filter(ReconciliationRunRow::tenant_id.eq(owner))
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|row| row.operator_sub)
                .collect(),
        ),
        incidents: sorted(
            SupportIncidentRow::query()
                .filter(SupportIncidentRow::tenant_id.eq(owner))
                .get()
                .await
                .unwrap()
                .into_iter()
                .map(|row| row.title)
                .collect(),
        ),
    }
}

fn labels(names: &[&str]) -> Vec<String> {
    sorted(names.iter().map(|name| (*name).to_owned()).collect())
}

/// One finished row of each kind that is old enough, one that is not old enough, and every kind of
/// row that is not finished, however old.
async fn seed(owner: u64, subscription: u64) {
    delivery(owner, subscription, "wh-accepted-old", "accepted", Some(91), 91).await;
    delivery(owner, subscription, "wh-accepted-young", "accepted", Some(89), 89).await;
    delivery(owner, subscription, "wh-discarded-old", "discarded", None, 91).await;
    delivery(owner, subscription, "wh-discarded-young", "discarded", None, 89).await;
    delivery(owner, subscription, "wh-pending-old", "pending", None, 400).await;
    delivery(owner, subscription, "wh-failed-old", "failed", None, 400).await;

    inbox(owner, "in-processed-old", "processed", Some(91), 91).await;
    inbox(owner, "in-processed-young", "processed", Some(89), 89).await;
    inbox(owner, "in-discarded-old", "discarded", None, 91).await;
    inbox(owner, "in-discarded-young", "discarded", None, 89).await;
    for waiting in ["received", "processing", "failed", "dead"] {
        inbox(owner, &format!("in-{waiting}-old"), waiting, None, 400).await;
    }

    action(owner, "act-webhook-old", "webhook", 91).await;
    action(owner, "act-webhook-young", "webhook", 89).await;
    action(owner, "act-inbox-old", "inbox", 400).await;
    action(owner, "act-accounting-old", "accounting", 400).await;
    action(owner, "act-notification-old", "notification", 400).await;
    // The only mark that an event of the outbox was set aside: it stays however old.
    action(owner, "act-outbox-old", OUTBOX, 1000).await;

    run_of(owner, "run-old", 181).await;
    run_of(owner, "run-young", 179).await;

    incident(owner, "inc-resolved-old", "resolved", Some(731)).await;
    incident(owner, "inc-resolved-young", "resolved", Some(729)).await;
    for open in ["open", "acknowledged", "mitigated"] {
        incident(owner, &format!("inc-{open}-old"), open, None).await;
    }
}

#[laravel::test(app = create)]
async fn what_is_over_and_old_is_let_go_and_nothing_else_is(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let owner = here(async |tenant| tenant.id).await;
    here(async |_| seed(owner, subscription).await).await;
    insert_target(owner).await;

    let purged = purge().await;

    assert_eq!(
        purged,
        Purged {
            webhook_deliveries: 2,
            inbox_events: 2,
            dead_letter_actions: 4,
            reconciliation_runs: 1,
            resolved_incidents: 1,
        }
    );
    assert_eq!(
        here(async |_| left(owner).await).await,
        Left {
            deliveries: labels(&[
                "wh-accepted-young",
                "wh-discarded-young",
                "wh-failed-old",
                "wh-pending-old"
            ]),
            inbox: labels(&[
                "in-dead-old",
                "in-discarded-young",
                "in-failed-old",
                "in-processed-young",
                "in-processing-old",
                "in-received-old",
            ]),
            actions: labels(&["act-outbox-old", "act-webhook-young"]),
            runs: labels(&["run-young"]),
            incidents: labels(&[
                "inc-acknowledged-old",
                "inc-mitigated-old",
                "inc-open-old",
                "inc-resolved-young",
            ]),
        }
    );
    // The service level targets belong to no incident and stay.
    let targets = here(async |_| SupportSlaTargetRow::query().get().await.unwrap().len()).await;
    assert_eq!(targets, 1);
}

async fn insert_target(owner: u64) {
    here(async |_| {
        insert!(SupportSlaTargetRow {
            tenant_id: owner,
            severity: "S1".to_owned(),
            respond_minutes: Some(30),
            restore_minutes: Some(240),
        })
        .await
        .unwrap();
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_row_is_let_go_only_once_it_is_older_than_its_time(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let owner = here(async |tenant| tenant.id).await;
    let cutoff = Cutoffs::at(now()).webhook_deliveries;
    here(async |_| {
        for (label, at) in [
            ("exactly-at", cutoff),
            ("a-second-younger", cutoff + 1.seconds()),
            ("a-second-older", cutoff - 1.seconds()),
        ] {
            insert!(WebhookDeliveryRow {
                tenant_id: owner,
                subscription_id: subscription,
                event_id: label.to_owned(),
                event_name: "hrms.employee.created.v1".to_owned(),
                body: "{}".to_owned(),
                status: "accepted".to_owned(),
                attempts: 1,
                resends: 0,
                accepted_at: Some(at),
            })
            .await
            .unwrap();
        }
    })
    .await;

    assert_eq!(purge().await.webhook_deliveries, 1);
    assert_eq!(
        here(async |_| left(owner).await.deliveries).await,
        labels(&["a-second-younger", "exactly-at"])
    );
}

#[laravel::test(app = create)]
async fn a_second_pass_lets_go_of_nothing_and_writes_nothing(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let owner = here(async |tenant| tenant.id).await;
    here(async |_| seed(owner, subscription).await).await;

    assert_eq!(purge().await.total(), 10);
    let before = here(async |_| left(owner).await).await;
    let trail = audits("integrations.retention_purged").await.len();

    assert_eq!(purge().await, Purged::default());
    assert_eq!(here(async |_| left(owner).await).await, before);
    assert_eq!(audits("integrations.retention_purged").await.len(), trail);
}

#[laravel::test(app = create)]
async fn the_trail_says_how_many_went_and_nothing_of_what_they_held(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let owner = here(async |tenant| tenant.id).await;
    here(async |_| seed(owner, subscription).await).await;
    let older: Vec<u64> = audits("").await.into_iter().map(|row| row.id).collect();

    purge().await;

    let written = audits("integrations.retention_purged").await;
    assert_eq!(written.len(), 1);
    let entry = &written[0];
    assert_eq!(entry.actor_sub, None);
    assert_eq!(
        entry.meta.0,
        serde_json::json!({
            "dead_letter_actions": 4,
            "inbox_events": 2,
            "reconciliation_runs": 1,
            "resolved_incidents": 1,
            "webhook_deliveries": 2,
        })
    );
    let said = entry.meta.0.to_string();
    for label in ["wh-", "in-", "act-", "run-", "inc-", "sub-sari"] {
        assert!(!said.contains(label), "{said}");
    }
    // Nothing of the trail that was there is gone: the audit rows only grew.
    let now: Vec<u64> = audits("").await.into_iter().map(|row| row.id).collect();
    assert!(older.iter().all(|id| now.contains(id)));
    assert_eq!(now.len(), older.len() + 1);
}

#[laravel::test(app = create)]
async fn a_pass_that_lets_go_of_nothing_writes_no_line_in_the_trail(app: Application) {
    office(&app).await;
    let owner = here(async |tenant| tenant.id).await;
    here(async |_| run_of(owner, "run-young", 5).await).await;

    assert_eq!(purge().await, Purged::default());
    assert!(audits("integrations.retention_purged").await.is_empty());
}

#[laravel::test(app = create)]
async fn what_a_person_set_aside_is_counted_from_the_day_they_did_it(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let owner = here(async |tenant| tenant.id).await;
    // It failed a long time ago, and was set aside only now: its time starts now.
    here(async |_| delivery(owner, subscription, "wh-failed", "failed", None, 100).await).await;
    let id = here(async |_| {
        WebhookDeliveryRow::query()
            .filter(WebhookDeliveryRow::event_id.eq("wh-failed".to_owned()))
            .first()
            .await
            .unwrap()
            .unwrap()
            .id
    })
    .await;
    here(async |tenant| {
        let actor = person("sub-sari").await;
        manage_dead_letters::discard(
            &dead_letter_ports(),
            &tenant,
            &actor,
            Source::Webhook,
            id,
            "Sudah tidak dipakai",
        )
        .await
        .unwrap()
        .unwrap();
    })
    .await;

    app.travel((89 * 24).hours());
    assert_eq!(purge().await.webhook_deliveries, 0);
    app.travel((2 * 24).hours());
    let purged = purge().await;
    assert_eq!((purged.webhook_deliveries, purged.dead_letter_actions), (1, 1));
}

#[laravel::test(app = create)]
async fn the_note_of_a_discarded_outbox_event_is_never_let_go_of(app: Application) {
    office(&app).await;
    let owner = here(async |tenant| tenant.id).await;
    here(async |tenant| {
        let by = Discard {
            reason: "Tidak perlu".to_owned(),
            actor_sub: "sub-sari".to_owned(),
        };
        record_discard(TenantScope::of(&tenant), OUTBOX, 7, "evt-7", &by)
            .await
            .unwrap();
        record_discard(TenantScope::of(&tenant), "webhook", 8, "evt-8", &by)
            .await
            .unwrap();
    })
    .await;

    app.travel((5 * 365 * 24).hours());
    let purged = purge().await;

    assert_eq!(purged.dead_letter_actions, 1);
    assert_eq!(here(async |_| left(owner).await.actions).await, labels(&["evt-7"]));
}

#[laravel::test(app = create)]
async fn another_tenants_rows_are_not_touched_in_this_database_or_in_theirs(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let owner = here(async |tenant| tenant.id).await;
    let theirs = owner + 1000;
    here(async |_| {
        seed(owner, subscription).await;
        // Rows of another tenant that landed in this database all the same.
        let other_subscription = insert_subscription(theirs).await;
        seed(theirs, other_subscription).await;
    })
    .await;
    // And the other tenant's own database, with its own old rows.
    let elsewhere = in_tenant("sentosa", async || {
        let other = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id("sentosa")),
            insert!(Tenant {
                name: "sentosa".to_owned(),
                ..
            }),
        )
        .await
        .unwrap();
        let sub = insert_subscription(other.id).await;
        seed(other.id, sub).await;

        (other.id, left(other.id).await)
    })
    .await;

    purge().await;

    assert_eq!(
        here(async |_| left(theirs).await).await,
        Left {
            deliveries: labels(&[
                "wh-accepted-old",
                "wh-accepted-young",
                "wh-discarded-old",
                "wh-discarded-young",
                "wh-failed-old",
                "wh-pending-old",
            ]),
            inbox: labels(&[
                "in-dead-old",
                "in-discarded-old",
                "in-discarded-young",
                "in-failed-old",
                "in-processed-old",
                "in-processed-young",
                "in-processing-old",
                "in-received-old",
            ]),
            actions: labels(&[
                "act-accounting-old",
                "act-inbox-old",
                "act-notification-old",
                "act-outbox-old",
                "act-webhook-old",
                "act-webhook-young",
            ]),
            runs: labels(&["run-old", "run-young"]),
            incidents: labels(&[
                "inc-acknowledged-old",
                "inc-mitigated-old",
                "inc-open-old",
                "inc-resolved-old",
                "inc-resolved-young",
            ]),
        }
    );
    let after = in_tenant("sentosa", async || left(elsewhere.0).await).await;
    assert_eq!(after, elsewhere.1);
}

async fn insert_subscription(owner: u64) -> u64 {
    use crate::domains::integrations::infrastructure::records::IntegrationSubscription;

    insert!(IntegrationSubscription {
        tenant_id: owner,
        name: "Lain".to_owned(),
        url: URL_A.to_owned(),
        patterns: Json(vec!["hrms.employee.*".to_owned()]),
        secret_kind: "sealed".to_owned(),
        active: true,
        failures: 0,
        receives_after: 0,
        created_by_sub: "sub-sari".to_owned(),
    })
    .await
    .unwrap()
    .id
}

#[laravel::test(app = create)]
async fn the_command_lets_go_in_every_tenant_and_is_on_the_schedule(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let owner = here(async |tenant| tenant.id).await;
    here(async |_| seed(owner, subscription).await).await;
    let other = in_tenant("sentosa", async || {
        let other = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id("sentosa")),
            insert!(Tenant {
                name: "sentosa".to_owned(),
                ..
            }),
        )
        .await
        .unwrap();
        let sub = insert_subscription(other.id).await;
        seed(other.id, sub).await;

        other.id
    })
    .await;

    let listed = app.command("schedule:list").await;
    listed
        .assert_successful()
        .assert_output_contains("integrations:purge-old");
    let line = listed
        .output()
        .lines()
        .find(|line| line.contains("integrations:purge-old"))
        .expect("a line for the purge");
    assert!(line.contains("20"), "{line}");

    app.command("integrations:purge-old")
        .await
        .assert_successful()
        .assert_output_contains(
            "4 pengiriman webhook, 4 webhook masuk, 8 catatan antrean gagal, 2 rekonsiliasi, 2 insiden dibuang",
        );

    for (slug, id) in [("maju-jaya", owner), ("sentosa", other)] {
        let kept = in_tenant(slug, async || left(id).await).await;
        assert_eq!(kept.runs, labels(&["run-young"]), "{slug}");
        assert_eq!(kept.actions, labels(&["act-outbox-old", "act-webhook-young"]), "{slug}");
    }
}
