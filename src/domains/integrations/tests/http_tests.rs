//! The pages of the operator of integrations: subscriptions, the queue of what failed, the
//! reconciliation, the health of the connections, and the incidents. They are the use cases of K12
//! to K16 behind a signed-in session: every page and every write is `integrations.manage` and
//! nothing less, a page carries no secret, no body of an event, and nothing of another organisation,
//! and what is done twice is done once.

use std::collections::BTreeSet;

use laravel::http::client::Attachment;
use laravel::model::{create as insert, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use super::subscription_tests::{FROM_ENV, OWN, SECRET, URL_A, audits, person, register};
use super::webhook_delivery_tests::publish as publish_event;
use crate::domains::integrations::domain::incident::{IncidentKind, NewIncident, Severity};
use crate::domains::integrations::domain::repositories::{
    IncidentRepository, ReconciliationRepository, SubscriptionRepository,
};
use crate::domains::integrations::domain::secret_ref::SecretRef;
use crate::domains::integrations::domain::subscription::NewSubscription;
use crate::domains::integrations::domain::{Kind, NewRun, Window};
use crate::domains::integrations::infrastructure::postgres_incident_repository::PostgresIncidentRepository;
use crate::domains::integrations::infrastructure::postgres_reconciliation_repository::PostgresReconciliationRepository;
use crate::domains::integrations::infrastructure::postgres_subscription_repository::PostgresSubscriptionRepository;
use crate::domains::integrations::infrastructure::records::{
    IntegrationSubscription, ReconciliationRunRow, SupportIncidentRow, WebhookDeliveryRow,
};
use crate::domains::integrations::{IncidentDraft, incident_ports, manage_incidents};
use crate::shared::auth::access::permission;
use crate::shared::events;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, tenant};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

/// What a failed delivery carries in its body, which no page may show.
const BODY_MARKER: &str = "TEKS-BADAN-RAHASIA-9137";
const NEW_SECRET: &str = "rahasia-baru-yang-cukup-panjang-2";

/// Sari manages the integrations; Budi may only look at himself.
struct Staff {
    manager: Person,
    outsider: Person,
}

impl Staff {
    async fn open(app: &Application) -> Self {
        app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
        let platform = platform();
        let _web = platform.serve();

        Self {
            manager: Person::with(
                app,
                &platform,
                "sub-sari",
                &[permission::INTEGRATIONS_MANAGE, permission::SELF_VIEW],
            )
            .await,
            outsider: Person::with(app, &platform, "sub-budi", &[permission::SELF_VIEW]).await,
        }
    }
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

async fn here<T>(work: impl AsyncFnOnce(Tenant) -> T) -> T {
    in_tenant("maju-jaya", async || work(tenant().await).await).await
}

/// A write from a page, as the browser's client sends it: JSON, saying which tenant it was opened for.
fn stamped(mut body: Value) -> Value {
    body["tenant"] = json!(tenant_id("maju-jaya"));

    body
}

fn request(app: &Application, who: &Person, verb: &str, path: &str) -> TestRequest {
    let request = match verb {
        "post" => app.post(path),
        "put" => app.put(path),
        _ => app.delete(path),
    };

    request
        .with_cookies_from(&who.cookies)
        .from("/integrations/subscriptions")
        .header("accept", "application/json")
}

async fn send(app: &Application, who: &Person, verb: &str, path: &str, body: Value) -> TestResponse {
    request(app, who, verb, path).json(stamped(body)).await
}

async fn open(app: &Application, who: &Person, path: &str) -> TestResponse {
    who.get(app, path).await
}

/// A page with its deferred props loaded.
async fn page(app: &Application, who: &Person, path: &str) -> laravel::inertia::AssertablePage {
    open(app, who, path)
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await
}

/// What the page carries before the deferred props come: a reload for them brings those alone.
async fn shell(app: &Application, who: &Person, path: &str) -> Value {
    let opened = open(app, who, path).await.assert_ok().assert_inertia();

    serde_json::to_value(&opened.page().props).unwrap()
}

fn props(page: &laravel::inertia::AssertablePage) -> Value {
    serde_json::to_value(&page.page().props).unwrap()
}

fn text_of(page: &laravel::inertia::AssertablePage) -> String {
    serde_json::to_string(&page.page().props).unwrap()
}

/// Every key of a document, at any depth.
fn keys_of(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                found.insert(key.clone());
                keys_of(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| keys_of(item, found)),
        _ => {}
    }
}

/// The fields a refusal of a write says something about.
fn refused_fields(response: &TestResponse) -> BTreeSet<String> {
    let body: Value = serde_json::from_str(&response.text()).expect("a JSON answer");

    body["errors"]
        .as_object()
        .map(|errors| errors.keys().cloned().collect())
        .unwrap_or_default()
}

async fn subscriptions() -> Vec<IntegrationSubscription> {
    here(async |_| {
        IntegrationSubscription::query()
            .order_by(IntegrationSubscription::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn deliveries() -> Vec<WebhookDeliveryRow> {
    here(async |_| {
        WebhookDeliveryRow::query()
            .order_by(WebhookDeliveryRow::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn incidents() -> Vec<SupportIncidentRow> {
    here(async |_| {
        SupportIncidentRow::query()
            .order_by(SupportIncidentRow::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn runs() -> Vec<ReconciliationRunRow> {
    here(async |_| {
        ReconciliationRunRow::query()
            .order_by(ReconciliationRunRow::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

/// A delivery that failed, with a body that must not be shown.
async fn failed_delivery(subscription: u64, event_id: &str) -> u64 {
    here(async |tenant| {
        insert!(WebhookDeliveryRow {
            tenant_id: tenant.id,
            subscription_id: subscription,
            event_id: event_id.to_owned(),
            event_name: "hrms.employee.created.v1".to_owned(),
            body: json!({ "note": BODY_MARKER }).to_string(),
            status: "failed".to_owned(),
            attempts: 6,
            resends: 0,
            failed_at: Some(now()),
            last_error: Some("Penerima menjawab HTTP 500".to_owned()),
        })
        .await
        .unwrap()
        .id
    })
    .await
}

async fn open_incident(severity: Severity, title: &str) -> u64 {
    let title = title.to_owned();
    here(async |tenant| {
        let actor = person("sub-sari").await;
        manage_incidents::open(
            &incident_ports(),
            &tenant,
            &actor,
            IncidentDraft {
                severity,
                title,
                reference: None,
            },
        )
        .await
        .unwrap()
        .expect("opened")
        .id
    })
    .await
}

fn valid_subscription() -> Value {
    json!({
        "name": "Gudang data",
        "url": URL_A,
        "patterns": ["hrms.employee.*"],
        "secret": SECRET,
    })
}

fn without_secret() -> Value {
    let mut body = valid_subscription();
    body.as_object_mut().unwrap().remove("secret");

    body
}

const PAGES: [(&str, &str); 5] = [
    ("/integrations/subscriptions", "integrations/Subscriptions"),
    ("/integrations/dead-letters", "integrations/DeadLetters"),
    ("/integrations/reconciliation", "integrations/Reconciliation"),
    ("/integrations/health", "integrations/Health"),
    ("/integrations/incidents", "integrations/Incidents"),
];

// Who may open what.

#[laravel::test(app = create)]
async fn every_page_needs_integrations_manage_and_nothing_less(app: Application) {
    let staff = Staff::open(&app).await;

    for (path, component) in PAGES {
        open(&app, &staff.outsider, path).await.assert_status(403);
        open(&app, &staff.manager, path)
            .await
            .assert_ok()
            .assert_inertia()
            .component(component);
    }
}

#[laravel::test(app = create)]
async fn every_write_needs_integrations_manage_and_writes_nothing_without_it(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let letter = failed_delivery(sub.id, "e-1").await;
    let incident = open_incident(Severity::S3, "Satu").await;
    let before = (
        subscriptions().await.len(),
        deliveries().await[0].status.clone(),
        incidents().await.len(),
    );
    let written = audits("integrations.").await.len();

    let writes = [
        ("post", "/integrations/subscriptions".to_owned(), valid_subscription()),
        (
            "put",
            format!("/integrations/subscriptions/{}", sub.id),
            valid_subscription(),
        ),
        (
            "delete",
            format!("/integrations/subscriptions/{}/activation", sub.id),
            json!({}),
        ),
        (
            "put",
            format!("/integrations/subscriptions/{}/secret", sub.id),
            json!({ "secret": NEW_SECRET }),
        ),
        (
            "post",
            format!("/integrations/dead-letters/webhook/{letter}/resend"),
            json!({}),
        ),
        (
            "post",
            "/integrations/dead-letters/webhook/resends".to_owned(),
            json!({ "items": [letter] }),
        ),
        (
            "delete",
            format!("/integrations/dead-letters/webhook/{letter}"),
            json!({ "reason": "Tidak perlu" }),
        ),
        (
            "post",
            "/integrations/reconciliation".to_owned(),
            json!({ "kind": "internal", "from": "2026-12-14", "to": "2026-12-14" }),
        ),
        (
            "post",
            "/integrations/reconciliation/1/redelivery".to_owned(),
            json!({}),
        ),
        (
            "post",
            "/integrations/incidents".to_owned(),
            json!({ "severity": "S1", "title": "Baru" }),
        ),
        (
            "post",
            format!("/integrations/incidents/{incident}/acknowledgement"),
            json!({}),
        ),
        (
            "post",
            format!("/integrations/incidents/{incident}/mitigation"),
            json!({ "note": "Ya" }),
        ),
        (
            "post",
            format!("/integrations/incidents/{incident}/resolution"),
            json!({ "note": "Ya" }),
        ),
        (
            "put",
            "/integrations/sla-targets/S1".to_owned(),
            json!({ "respond_minutes": 30 }),
        ),
    ];
    for (verb, path, body) in writes {
        send(&app, &staff.outsider, verb, &path, body).await.assert_status(403);
    }

    let after = (
        subscriptions().await.len(),
        deliveries().await[0].status.clone(),
        incidents().await.len(),
    );
    assert_eq!(before, after, "a refused write changed something");
    assert!(runs().await.is_empty());
    assert_eq!(
        audits("integrations.").await.len(),
        written,
        "a refused write was written down"
    );
}

// What a page carries.

#[laravel::test(app = create)]
async fn props_carry_no_secret_no_body_and_no_restricted_field(app: Application) {
    let staff = Staff::open(&app).await;
    let sealed_one = register(URL_A, &["hrms.employee.*"]).await;
    let env_one = super::subscription_tests::register_as(
        "sub-sari",
        false,
        super::subscription_tests::draft(
            "https://penerima-b.example.test/hook",
            &["hrms.payroll.*"],
            &format!("env:{OWN}ERP"),
        ),
    )
    .await
    .expect("registered by reference");
    failed_delivery(sealed_one.id, "e-1").await;
    open_incident(Severity::S2, "Gangguan").await;

    let mut seen = BTreeSet::new();
    let mut text = String::new();
    for (path, _) in PAGES {
        let loaded = page(&app, &staff.manager, path).await;
        keys_of(&props(&loaded), &mut seen);
        text.push_str(&text_of(&loaded));
    }

    // What was kept secret, and what was sent, are nowhere in what the pages carry.
    for banned in [SECRET, FROM_ENV, BODY_MARKER, "sealed_secret", "signing_secret"] {
        assert!(!text.contains(banned), "a page carries {banned}");
    }
    for banned in [
        "secret",
        "signing_secret",
        "sealed_secret",
        "body",
        "payload",
        "restricted",
        "previous_secret",
    ] {
        assert!(!seen.contains(banned), "a page has a prop called {banned}: {seen:?}");
    }

    // What a person may be told of a secret is how it is kept, and the name of a variable.
    let listed = page(&app, &staff.manager, "/integrations/subscriptions").await;
    let all = props(&listed);
    let plain = shell(&app, &staff.manager, "/integrations/subscriptions").await;
    let by_id = |id: u64| {
        all["subscriptions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["id"] == json!(id))
            .cloned()
            .expect("listed")
    };
    assert_eq!(by_id(sealed_one.id)["secret_kind"], "sealed");
    assert_eq!(by_id(sealed_one.id)["secret_reference"], Value::Null);
    assert_eq!(by_id(env_one.id)["secret_kind"], "env");
    assert_eq!(by_id(env_one.id)["secret_reference"], format!("env:{OWN}ERP"));
    assert_eq!(by_id(env_one.id)["secret_stale"], false);
    assert_eq!(by_id(sealed_one.id)["secret_stale"], false);
    // The rule for the name of a variable is told with the page, so that it is not guessed.
    assert_eq!(plain["rules"]["env_prefix"], OWN);
    assert!(
        plain["events"].as_array().unwrap().len() > 50,
        "the catalog is offered to choose from"
    );
    // An event that a newer version replaces is offered with what to do about it; the new one is not.
    let event = |name: &str| {
        plain["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["name"] == name)
            .cloned()
            .expect("in the catalog")
    };
    assert!(
        event("hrms.payroll.cutoff_reopened.v1")["deprecated"]
            .as_str()
            .unwrap()
            .contains("Usang")
    );
    assert_eq!(event("hrms.payroll.cutoff_reopened.v2")["deprecated"], Value::Null);
    assert_eq!(event("hrms.payroll.cutoff_locked.v1")["deprecated"], Value::Null);
}

#[laravel::test(app = create)]
async fn the_queue_tells_where_each_item_came_from_and_why_and_nothing_of_what_was_sent(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let letter = failed_delivery(sub.id, "e-1").await;

    let queue = page(&app, &staff.manager, "/integrations/dead-letters").await;
    let found = props(&queue);
    let first = &found["letters"][0];
    assert_eq!(first["source"], "webhook");
    assert_eq!(first["id"], json!(letter));
    assert_eq!(first["event"], "hrms.employee.created.v1");
    assert_eq!(first["error"], "Penerima menjawab HTTP 500");
    assert_eq!(first["target"], "Gudang data");
    assert!(!text_of(&queue).contains(BODY_MARKER));

    // One source narrows it.
    let other = page(&app, &staff.manager, "/integrations/dead-letters?source=inbox").await;
    assert_eq!(props(&other)["letters"], json!([]));
    assert_eq!(
        shell(&app, &staff.manager, "/integrations/dead-letters?source=inbox").await["source"],
        "inbox"
    );
}

// What a tenant sees.

#[laravel::test(app = create)]
async fn another_organisations_rows_are_not_on_any_page_and_cannot_be_reached(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let (theirs_subscription, theirs_letter, theirs_run, theirs_incident) = here(async |tenant| {
        // Rows of another organisation in this database.
        let other = Tenant {
            id: tenant.id + 1000,
            ..tenant.clone()
        };
        let scope = TenantScope::of(&other);
        let subscription = PostgresSubscriptionRepository
            .add(
                scope,
                &NewSubscription {
                    name: "Langganan milik lain".to_owned(),
                    url: "https://lain.example.test/hook".to_owned(),
                    patterns: vec!["*".to_owned()],
                    secret: SecretRef::Sealed(SECRET.to_owned()),
                    created_by_sub: "sub-lain".to_owned(),
                },
            )
            .await
            .unwrap();
        let letter = insert!(WebhookDeliveryRow {
            tenant_id: other.id,
            subscription_id: sub.id,
            event_id: "milik-lain".to_owned(),
            event_name: "hrms.employee.created.v1".to_owned(),
            body: "{}".to_owned(),
            status: "failed".to_owned(),
            attempts: 6,
            resends: 0,
            failed_at: Some(now()),
            last_error: Some("Galat milik lain".to_owned()),
        })
        .await
        .unwrap()
        .id;
        let run = PostgresReconciliationRepository
            .add(
                scope,
                &NewRun {
                    kind: Kind::Internal,
                    subscription_id: None,
                    window: Window::new(now() - 1.hours(), now()).unwrap(),
                    operator_sub: "sub-lain".to_owned(),
                    published: 99,
                    received: None,
                    matched: 0,
                    missing: 99,
                    unknown: 0,
                    duplicates: 0,
                    orphans: 99,
                    recreated: 0,
                    missing_ids: vec![],
                    unknown_ids: vec![],
                },
            )
            .await
            .unwrap();
        let incident = PostgresIncidentRepository
            .add(
                scope,
                &NewIncident {
                    kind: IncidentKind::Manual,
                    severity: Severity::S1,
                    title: "Insiden milik lain".to_owned(),
                    reference: None,
                    opened_by_sub: None,
                    auto_key: None,
                    opened_at: now(),
                },
            )
            .await
            .unwrap();

        (subscription, letter, run, incident)
    })
    .await;
    // And what the database of another organisation holds under the number of this one.
    in_tenant("sentosa", async || {
        let mine = tenant().await;
        let scope = TenantScope::of(&mine);
        PostgresIncidentRepository
            .add(
                scope,
                &NewIncident {
                    kind: IncidentKind::Manual,
                    severity: Severity::S1,
                    title: "Insiden di basis data lain".to_owned(),
                    reference: None,
                    opened_by_sub: None,
                    auto_key: None,
                    opened_at: now(),
                },
            )
            .await
            .unwrap();
    })
    .await;

    for (path, _) in PAGES {
        let text = text_of(&page(&app, &staff.manager, path).await);
        for theirs in [
            "milik lain",
            "Milik lain",
            "Galat milik lain",
            "basis data lain",
            "lain.example.test",
        ] {
            assert!(!text.contains(theirs), "{path} shows {theirs}");
        }
    }
    let health = props(&page(&app, &staff.manager, "/integrations/health").await);
    let counted: u64 = health["health"]["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|connection| connection["errors"].as_u64().unwrap_or(0))
        .sum();
    assert_eq!(counted, 0, "the health of another organisation is counted");

    // Nor can it be reached by its number.
    let before = (
        subscriptions().await.len(),
        deliveries()
            .await
            .into_iter()
            .filter(|row| row.status == "failed")
            .count(),
    );
    send(
        &app,
        &staff.manager,
        "put",
        &format!("/integrations/subscriptions/{theirs_subscription}"),
        without_secret(),
    )
    .await
    .assert_status(404);
    send(
        &app,
        &staff.manager,
        "post",
        &format!("/integrations/subscriptions/{theirs_subscription}/activation"),
        json!({}),
    )
    .await
    .assert_status(404);
    send(
        &app,
        &staff.manager,
        "put",
        &format!("/integrations/subscriptions/{theirs_subscription}/secret"),
        json!({ "secret": NEW_SECRET }),
    )
    .await
    .assert_status(404);
    send(
        &app,
        &staff.manager,
        "post",
        &format!("/integrations/dead-letters/webhook/{theirs_letter}/resend"),
        json!({}),
    )
    .await
    .assert_status(422);
    send(
        &app,
        &staff.manager,
        "delete",
        &format!("/integrations/dead-letters/webhook/{theirs_letter}"),
        json!({ "reason": "Coba" }),
    )
    .await
    .assert_status(422);
    open(
        &app,
        &staff.manager,
        &format!("/integrations/dead-letters/webhook/{theirs_letter}"),
    )
    .await
    .assert_status(404);
    open(
        &app,
        &staff.manager,
        &format!("/integrations/reconciliation/{theirs_run}"),
    )
    .await
    .assert_status(404);
    send(
        &app,
        &staff.manager,
        "post",
        &format!("/integrations/reconciliation/{theirs_run}/redelivery"),
        json!({}),
    )
    .await
    .assert_status(404);
    for (step, body) in [
        ("acknowledgement", json!({})),
        ("mitigation", json!({ "note": "Ya" })),
        ("resolution", json!({ "note": "Ya" })),
    ] {
        send(
            &app,
            &staff.manager,
            "post",
            &format!("/integrations/incidents/{theirs_incident}/{step}"),
            body,
        )
        .await
        .assert_status(404);
    }
    here(async |tenant| {
        let theirs = SupportIncidentRow::query()
            .filter(SupportIncidentRow::tenant_id.eq(tenant.id + 1000))
            .first()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(theirs.status, "open");
        let row = WebhookDeliveryRow::query()
            .filter(WebhookDeliveryRow::tenant_id.eq(tenant.id + 1000))
            .first()
            .await
            .unwrap()
            .unwrap();
        assert_eq!((row.status.as_str(), row.resends), ("failed", 0));
    })
    .await;
    assert_eq!(
        before,
        (
            subscriptions().await.len(),
            deliveries()
                .await
                .into_iter()
                .filter(|row| row.status == "failed")
                .count(),
        )
    );
}

// Subscriptions.

#[laravel::test(app = create)]
async fn a_subscription_is_saved_with_a_secret_that_is_never_shown_again(app: Application) {
    let staff = Staff::open(&app).await;

    send(
        &app,
        &staff.manager,
        "post",
        "/integrations/subscriptions",
        valid_subscription(),
    )
    .await
    .assert_redirect();
    let saved = subscriptions().await;
    assert_eq!(saved.len(), 1);
    assert_eq!((saved[0].secret_kind.as_str(), saved[0].active), ("sealed", true));
    assert_eq!(audits("integrations.subscription_saved").await.len(), 1);

    let listed = page(&app, &staff.manager, "/integrations/subscriptions").await;
    assert!(!text_of(&listed).contains(SECRET));
    assert_eq!(props(&listed)["subscriptions"][0]["name"], "Gudang data");
    assert!(
        !serde_json::to_string(
            &audits("integrations.")
                .await
                .iter()
                .map(|row| row.meta.0.clone())
                .collect::<Vec<_>>()
        )
        .unwrap()
        .contains(SECRET)
    );
}

#[laravel::test(app = create)]
async fn saving_a_subscription_refuses_a_secret_reference_that_is_not_valid(app: Application) {
    let staff = Staff::open(&app).await;
    let refused = |secret: &str| {
        let mut body = valid_subscription();
        body["secret"] = json!(secret);

        body
    };

    for (secret, why) in [
        (
            "env:APP_KEY",
            "a variable of the application, which a signature could give away",
        ),
        ("env:HRMS_INTEGRATION_", "a variable with no name after the prefix"),
        ("env:HRMS_INTEGRATION_lower", "a name that is not upper case"),
        (
            "env:HRMS_INTEGRATION_NOT_SET_ANYWHERE",
            "a variable nobody has set, and no company's",
        ),
        (
            "env:HRMS_INTEGRATION_B2E49D7C51F34A868C2D70A1F5E9D322_ERP",
            "a variable of another company",
        ),
        (
            "env:HRMS_INTEGRATION_ERP",
            "the name from before there was a prefix per company",
        ),
        ("pendek", "a secret that is too short"),
        ("", "no secret at all"),
    ] {
        let response = send(
            &app,
            &staff.manager,
            "post",
            "/integrations/subscriptions",
            refused(secret),
        )
        .await;
        response.assert_status(422);
        assert!(
            refused_fields(&response).contains("secret"),
            "{why}: {:?}",
            refused_fields(&response)
        );
    }
    assert!(
        subscriptions().await.is_empty(),
        "a subscription was written with a secret that is not valid"
    );

    // What the person is told of another company's variable says nothing of it.
    let mut body = valid_subscription();
    body["secret"] = json!("env:HRMS_INTEGRATION_B2E49D7C51F34A868C2D70A1F5E9D322_ERP");
    let response = send(&app, &staff.manager, "post", "/integrations/subscriptions", body).await;
    response.assert_status(422);
    let said = response.text();
    for word in ["B2E49D7C", "51F34A86", "_ERP", "sentosa", "Sentosa"] {
        assert!(!said.contains(word), "{word}: {said}");
    }
    assert!(said.contains("awalan"), "{said}");
}

#[laravel::test(app = create)]
async fn saving_a_subscription_says_which_field_is_wrong_and_refuses_what_it_does_not_know(app: Application) {
    let staff = Staff::open(&app).await;
    let with = |field: &str, value: Value| {
        let mut body = valid_subscription();
        body[field] = value;

        body
    };

    for (field, value, wrong) in [
        ("name", json!(""), "name"),
        ("url", json!("http://publik.example.test/hook"), "url"),
        ("url", json!("https://pengguna:sandi@publik.example.test/hook"), "url"),
        ("patterns", json!([]), "patterns"),
        ("patterns", json!(["hrms.tidak.ada.v1"]), "patterns"),
        ("patterns", json!(["*"]), "everything"),
    ] {
        let response = send(
            &app,
            &staff.manager,
            "post",
            "/integrations/subscriptions",
            with(field, value),
        )
        .await;
        response.assert_status(422);
        assert!(
            refused_fields(&response).contains(wrong),
            "{field}: {:?}",
            refused_fields(&response)
        );
    }
    // A body that names what only the server knows is refused whole.
    for extra in ["tenant_id", "created_by_sub", "active", "receives_after"] {
        send(
            &app,
            &staff.manager,
            "post",
            "/integrations/subscriptions",
            with(extra, json!(7)),
        )
        .await
        .assert_status(422);
    }
    assert!(subscriptions().await.is_empty());

    // Everything may leave only when it was agreed to in words.
    let mut everything = with("patterns", json!(["*"]));
    everything["everything"] = json!(true);
    send(&app, &staff.manager, "post", "/integrations/subscriptions", everything)
        .await
        .assert_redirect();
    assert_eq!(subscriptions().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_subscription_is_changed_switched_and_rotated_by_its_own_addresses(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let one = format!("/integrations/subscriptions/{}", sub.id);

    // Changing it leaves its secret alone, and says so when a secret is sent along.
    let mut change = valid_subscription();
    change["name"] = json!("Gudang baru");
    send(&app, &staff.manager, "put", &one, change.clone())
        .await
        .assert_status(422);
    change.as_object_mut().unwrap().remove("secret");
    send(&app, &staff.manager, "put", &one, change).await.assert_redirect();
    let kept = subscriptions().await;
    assert_eq!(kept[0].name, "Gudang baru");
    assert_eq!(kept[0].rotated_at, None);

    // Off and on again, each once.
    send(&app, &staff.manager, "delete", &format!("{one}/activation"), json!({}))
        .await
        .assert_redirect();
    assert!(!subscriptions().await[0].active);
    send(&app, &staff.manager, "post", &format!("{one}/activation"), json!({}))
        .await
        .assert_redirect();
    assert!(subscriptions().await[0].active);
    assert_eq!(audits("integrations.subscription_deactivated").await.len(), 1);
    assert_eq!(audits("integrations.subscription_activated").await.len(), 1);

    // A secret that does not pass is not taken, and the old one stays.
    for secret in ["env:APP_KEY", "pendek"] {
        let response = send(
            &app,
            &staff.manager,
            "put",
            &format!("{one}/secret"),
            json!({ "secret": secret }),
        )
        .await;
        response.assert_status(422);
        assert!(refused_fields(&response).contains("secret"));
    }
    assert_eq!(subscriptions().await[0].rotated_at, None);
    send(
        &app,
        &staff.manager,
        "put",
        &format!("{one}/secret"),
        json!({ "secret": NEW_SECRET }),
    )
    .await
    .assert_redirect();
    assert!(subscriptions().await[0].rotated_at.is_some());
    let listed = page(&app, &staff.manager, "/integrations/subscriptions").await;
    assert!(!text_of(&listed).contains(NEW_SECRET));
    assert!(props(&listed)["subscriptions"][0]["rotated_at"].is_string());

    // There is no such subscription.
    send(
        &app,
        &staff.manager,
        "put",
        "/integrations/subscriptions/999999",
        without_secret(),
    )
    .await
    .assert_status(404);
}

// The queue of what failed.

#[laravel::test(app = create)]
async fn resending_a_failed_item_twice_in_a_row_makes_one_delivery(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let letter = failed_delivery(sub.id, "e-1").await;
    let path = format!("/integrations/dead-letters/webhook/{letter}/resend");

    send(&app, &staff.manager, "post", &path, json!({}))
        .await
        .assert_redirect();
    let second = send(&app, &staff.manager, "post", &path, json!({})).await;
    second.assert_status(422);
    assert!(refused_fields(&second).contains("letter"));

    let all = deliveries().await;
    assert_eq!(all.len(), 1, "a second delivery was made");
    assert_eq!(
        (all[0].status.as_str(), all[0].attempts, all[0].resends),
        ("pending", 0, 1)
    );
    assert_eq!(
        all[0].body,
        json!({ "note": BODY_MARKER }).to_string(),
        "the body was not kept as it was"
    );
    assert_eq!(audits("integrations.webhook_resent").await.len(), 1);

    // It is not in the queue any more.
    let queue = props(&page(&app, &staff.manager, "/integrations/dead-letters").await);
    assert_eq!(queue["letters"], json!([]));
}

#[laravel::test(app = create)]
async fn several_items_of_one_source_are_sent_again_together_but_not_more_than_a_hundred(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let (one, two) = (
        failed_delivery(sub.id, "e-1").await,
        failed_delivery(sub.id, "e-2").await,
    );

    send(
        &app,
        &staff.manager,
        "post",
        "/integrations/dead-letters/webhook/resends",
        json!({ "items": [one, two, one] }),
    )
    .await
    .assert_redirect();
    let all = deliveries().await;
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|row| row.status == "pending" && row.resends == 1));

    let too_many: Vec<u64> = (1..=101).collect();
    let response = send(
        &app,
        &staff.manager,
        "post",
        "/integrations/dead-letters/webhook/resends",
        json!({ "items": too_many }),
    )
    .await;
    response.assert_status(422);
    assert!(refused_fields(&response).contains("items"));
    send(
        &app,
        &staff.manager,
        "post",
        "/integrations/dead-letters/nowhere/resends",
        json!({ "items": [1] }),
    )
    .await
    .assert_status(404);
}

#[laravel::test(app = create)]
async fn setting_an_item_aside_needs_a_reason_and_leaves_the_row(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let letter = failed_delivery(sub.id, "e-1").await;
    let path = format!("/integrations/dead-letters/webhook/{letter}");

    for body in [
        json!({}),
        json!({ "reason": "   " }),
        json!({ "reason": "x".repeat(501) }),
    ] {
        let response = send(&app, &staff.manager, "delete", &path, body).await;
        response.assert_status(422);
        assert!(refused_fields(&response).contains("reason"));
    }
    assert_eq!(deliveries().await[0].status, "failed");

    send(
        &app,
        &staff.manager,
        "delete",
        &path,
        json!({ "reason": "Penerima sudah ditutup" }),
    )
    .await
    .assert_redirect();
    let all = deliveries().await;
    assert_eq!(
        (all.len(), all[0].status.as_str()),
        (1, "discarded"),
        "an item is marked, not deleted"
    );
    assert_eq!(audits("integrations.dead_letter_discarded").await.len(), 1);
    // Twice is not again, and a source that is not one is not found.
    send(&app, &staff.manager, "delete", &path, json!({ "reason": "Lagi" }))
        .await
        .assert_status(422);
    send(
        &app,
        &staff.manager,
        "delete",
        "/integrations/dead-letters/nowhere/1",
        json!({ "reason": "Lagi" }),
    )
    .await
    .assert_status(404);
}

// Reconciliation.

async fn publish(subject: &str) -> String {
    publish_event(subject).await;
    here(async |tenant| {
        let newest = events::latest_id(TenantScope::of(&tenant)).await.unwrap();
        update!(crate::shared::events::OutboxEvent::query().filter(crate::shared::events::OutboxEvent::id.eq(newest)) {
            occurred_at: now(),
        })
        .await
        .unwrap();
        crate::shared::events::OutboxEvent::find_or_fail(newest)
            .await
            .unwrap()
            .event_id
    })
    .await
}

fn upload(app: &Application, who: &Person, body: Vec<(&str, String)>, file: Vec<u8>, name: &str) -> TestRequest {
    let mut fields: Vec<(String, String)> = body.into_iter().map(|(key, value)| (key.to_owned(), value)).collect();
    fields.push(("tenant".to_owned(), tenant_id("maju-jaya").to_owned()));

    app.post("/integrations/reconciliation")
        .with_cookies_from(&who.cookies)
        .from("/integrations/reconciliation")
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(file, name))
        .form(fields)
}

fn fields(subscription: u64) -> Vec<(&'static str, String)> {
    vec![
        ("kind", "list".to_owned()),
        ("subscription", subscription.to_string()),
        ("from", "2026-12-14".to_owned()),
        ("to", "2026-12-14".to_owned()),
    ]
}

#[laravel::test(app = create)]
async fn a_list_is_checked_against_what_was_sent_and_falls_into_three_groups(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let (kept, lost) = (publish("E-1").await, publish("E-2").await);
    events::relay().await.unwrap();
    let unknown = "99999999-9999-4999-8999-999999999999";
    let list = format!("event_id\n{kept}\n{kept}\n{unknown}\n");

    upload(&app, &staff.manager, fields(sub.id), list.into_bytes(), "daftar.csv")
        .await
        .assert_redirect();
    let all = runs().await;
    assert_eq!(all.len(), 1);
    let run = &all[0];
    assert_eq!(
        (
            run.kind.as_str(),
            run.published,
            run.matched,
            run.missing,
            run.unknown,
            run.duplicates
        ),
        ("list", 2, 1, 1, 1, 1)
    );
    assert_eq!(run.missing_ids.0, vec![lost.clone()]);
    assert_eq!(run.unknown_ids.0, vec![unknown.to_owned()]);

    // The page of the run says it in the three groups, with the ids, and the list was not kept.
    let shown = page(
        &app,
        &staff.manager,
        &format!("/integrations/reconciliation/{}", run.id),
    )
    .await;
    let plain = shell(
        &app,
        &staff.manager,
        &format!("/integrations/reconciliation/{}", run.id),
    )
    .await;
    let selected = &plain["selected"];
    assert_eq!(selected["missing"], 1);
    assert_eq!(selected["unknown"], 1);
    assert_eq!(selected["matched"], 1);
    assert_eq!(selected["duplicates"], 1);
    assert_eq!(selected["missing_ids"], json!([lost]));
    assert_eq!(selected["unknown_ids"], json!([unknown]));
    assert_eq!(selected["can_redeliver"], true);
    assert_eq!(selected["subscription"], "Gudang data");
    assert!(
        props(&shown)["runs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|one| one["id"] == json!(run.id))
    );
    assert_eq!(audits("integrations.reconciliation_run").await.len(), 1);

    // What the receiver lacks is sent again once, and twice is not again.
    let path = format!("/integrations/reconciliation/{}/redelivery", run.id);
    send(&app, &staff.manager, "post", &path, json!({}))
        .await
        .assert_redirect();
    let again = send(&app, &staff.manager, "post", &path, json!({})).await;
    again.assert_status(422);
    assert!(refused_fields(&again).contains("reconciliation"));
    let after = shell(
        &app,
        &staff.manager,
        &format!("/integrations/reconciliation/{}", run.id),
    )
    .await;
    assert_eq!(after["selected"]["can_redeliver"], false);
    assert_eq!(deliveries().await.len(), 2, "sending again made another delivery");
}

#[laravel::test(app = create)]
async fn a_list_that_cannot_be_read_is_refused_whole_and_nothing_is_written(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.employee.*"]).await;
    let good = "11111111-1111-4111-8111-111111111111";

    for (file, name) in [
        (format!("event_id\n{good}\nbukan-uuid\n").into_bytes(), "salah.csv"),
        (b"event_id\n".to_vec(), "kosong.csv"),
        (b"bukan berkas".to_vec(), "daftar.pdf"),
    ] {
        let response = upload(&app, &staff.manager, fields(sub.id), file, name).await;
        response.assert_status(422);
        assert!(
            refused_fields(&response).contains("file"),
            "{name}: {:?}",
            refused_fields(&response)
        );
    }
    // A subscription that is off, one that is not there, and days that run backwards.
    let mut off = fields(sub.id);
    off[1].1 = "999999".to_owned();
    upload(
        &app,
        &staff.manager,
        off,
        format!("e\n{good}\n").into_bytes(),
        "daftar.csv",
    )
    .await
    .assert_status(422);
    let mut backwards = fields(sub.id);
    backwards[2].1 = "2026-12-20".to_owned();
    upload(
        &app,
        &staff.manager,
        backwards,
        format!("e\n{good}\n").into_bytes(),
        "daftar.csv",
    )
    .await
    .assert_status(422);
    assert!(runs().await.is_empty(), "a run was written for a list that was refused");
}

#[laravel::test(app = create)]
async fn the_internal_run_makes_what_was_never_made_and_says_so(app: Application) {
    let staff = Staff::open(&app).await;
    register(URL_A, &["hrms.employee.*"]).await;
    publish("E-1").await;
    // The relay has not passed it on: it is not an orphan yet.
    send(
        &app,
        &staff.manager,
        "post",
        "/integrations/reconciliation",
        json!({ "kind": "internal", "from": "2026-12-14", "to": "2026-12-14" }),
    )
    .await
    .assert_redirect();
    let all = runs().await;
    assert_eq!((all[0].kind.as_str(), all[0].orphans), ("internal", 0));
    assert!(deliveries().await.is_empty());

    let shown = shell(
        &app,
        &staff.manager,
        &format!("/integrations/reconciliation/{}", all[0].id),
    )
    .await;
    assert_eq!(shown["selected"]["kind"], "internal");
    assert_eq!(shown["selected"]["can_redeliver"], false);
    assert_eq!(shown["payroll_path"], "/payroll/reconciliation");
}

// The health of the connections.

#[laravel::test(app = create)]
async fn the_health_tells_a_connection_nobody_set_up_from_a_healthy_one(app: Application) {
    let staff = Staff::open(&app).await;

    let bare = props(&page(&app, &staff.manager, "/integrations/health").await);
    let connections = bare["health"]["connections"].as_array().unwrap();
    let status = |key: &str| {
        connections
            .iter()
            .find(|one| one["key"] == key)
            .map(|one| one["status"].as_str().unwrap().to_owned())
            .unwrap_or_else(|| panic!("no connection {key}"))
    };
    assert_eq!(status("subscriptions"), "not_configured");
    assert_eq!(status("sso"), "managed");
    assert!(bare["health"]["at"].is_string());
    let sso = connections.iter().find(|one| one["key"] == "sso").unwrap();
    let known: Vec<&str> = sso["known"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["label"].as_str().unwrap())
        .collect();
    assert_eq!(known, vec!["suspended", "deleted"]);
    assert_eq!(sso["tried"], 0, "the sign-in of the platform is not judged");

    register(URL_A, &["hrms.employee.*"]).await;
    let set = props(&page(&app, &staff.manager, "/integrations/health").await);
    let keys: Vec<String> = set["health"]["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["key"].as_str().unwrap().to_owned())
        .collect();
    assert!(!keys.contains(&"subscriptions".to_owned()));
    assert!(keys.iter().any(|key| key.starts_with("subscription:")));
}

// Incidents.

#[laravel::test(app = create)]
async fn an_incident_goes_through_its_steps_and_mitigating_and_resolving_need_a_note(app: Application) {
    let staff = Staff::open(&app).await;

    send(&app, &staff.manager, "post", "/integrations/incidents", json!({ "severity": "S2", "title": "Webhook gudang gagal", "reference_kind": "subscription", "reference_id": "4" }))
        .await
        .assert_redirect();
    let id = incidents().await[0].id;
    let one = format!("/integrations/incidents/{id}");
    assert_eq!(incidents().await[0].status, "open");

    for (step, body) in [
        ("mitigation", json!({})),
        ("mitigation", json!({ "note": "  " })),
        ("resolution", json!({ "note": "x".repeat(501) })),
    ] {
        let response = send(&app, &staff.manager, "post", &format!("{one}/{step}"), body).await;
        response.assert_status(422);
        assert!(refused_fields(&response).contains("note"));
    }
    assert_eq!(incidents().await[0].status, "open");

    send(
        &app,
        &staff.manager,
        "post",
        &format!("{one}/acknowledgement"),
        json!({}),
    )
    .await
    .assert_redirect();
    assert_eq!(incidents().await[0].status, "acknowledged");
    // The same step twice is not taken twice.
    let twice = send(
        &app,
        &staff.manager,
        "post",
        &format!("{one}/acknowledgement"),
        json!({}),
    )
    .await;
    twice.assert_status(422);
    assert!(refused_fields(&twice).contains("incident"));
    send(
        &app,
        &staff.manager,
        "post",
        &format!("{one}/mitigation"),
        json!({ "note": "Dialihkan ke alamat cadangan" }),
    )
    .await
    .assert_redirect();
    send(
        &app,
        &staff.manager,
        "post",
        &format!("{one}/resolution"),
        json!({ "note": "Penerima pulih" }),
    )
    .await
    .assert_redirect();
    let done = &incidents().await[0];
    assert_eq!(done.status, "resolved");
    assert_eq!(done.mitigation.as_deref(), Some("Dialihkan ke alamat cadangan"));
    assert_eq!(done.resolution.as_deref(), Some("Penerima pulih"));
    send(
        &app,
        &staff.manager,
        "post",
        &format!("{one}/resolution"),
        json!({ "note": "Lagi" }),
    )
    .await
    .assert_status(422);
    for action in ["opened", "acknowledged", "mitigated", "resolved"] {
        assert_eq!(
            audits(&format!("integrations.incident_{action}")).await.len(),
            1,
            "{action}"
        );
    }

    let listed = props(&page(&app, &staff.manager, "/integrations/incidents").await);
    assert_eq!(listed["incidents"][0]["status"], "resolved");
    assert_eq!(
        listed["incidents"][0]["reference"],
        json!({ "kind": "subscription", "id": "4" })
    );
    assert_eq!(listed["incidents"][0]["automatic"], false);
}

#[laravel::test(app = create)]
async fn an_incident_that_is_not_well_formed_is_refused(app: Application) {
    let staff = Staff::open(&app).await;

    for (body, wrong) in [
        (json!({ "severity": "S1", "title": "" }), "title"),
        (json!({ "severity": "S1", "title": "x".repeat(201) }), "title"),
        (json!({ "severity": "S9", "title": "Baru" }), "severity"),
        (
            json!({ "severity": "S1", "title": "Baru", "reference_kind": "bukan", "reference_id": "1" }),
            "reference_kind",
        ),
        (
            json!({ "severity": "S1", "title": "Baru", "reference_kind": "run", "reference_id": "" }),
            "reference_id",
        ),
    ] {
        let response = send(&app, &staff.manager, "post", "/integrations/incidents", body).await;
        response.assert_status(422);
        assert!(
            refused_fields(&response).contains(wrong),
            "{wrong}: {:?}",
            refused_fields(&response)
        );
    }
    assert!(incidents().await.is_empty());
}

#[laravel::test(app = create)]
async fn the_clock_of_the_service_level_shows_only_where_a_target_was_agreed(app: Application) {
    let staff = Staff::open(&app).await;
    open_incident(Severity::S1, "Berat").await;
    open_incident(Severity::S3, "Ringan").await;

    // No default: nothing is agreed, and no incident has a clock.
    let bare = props(&page(&app, &staff.manager, "/integrations/incidents").await);
    let targets = shell(&app, &staff.manager, "/integrations/incidents").await["targets"].clone();
    assert!(
        targets
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one["respond_minutes"].is_null() && one["restore_minutes"].is_null())
    );
    assert!(
        bare["incidents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one["clock"]["respond"].is_null() && one["clock"]["restore"].is_null())
    );

    send(
        &app,
        &staff.manager,
        "put",
        "/integrations/sla-targets/S1",
        json!({ "respond_minutes": 30, "restore_minutes": null }),
    )
    .await
    .assert_redirect();
    let set = props(&page(&app, &staff.manager, "/integrations/incidents").await);
    let by_title = |title: &str| {
        set["incidents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["title"] == title)
            .cloned()
            .unwrap()
    };
    assert_eq!(by_title("Berat")["clock"]["respond"]["target_minutes"], 30);
    let agreed = shell(&app, &staff.manager, "/integrations/incidents").await["targets"].clone();
    assert_eq!(
        agreed[0],
        json!({ "severity": "S1", "respond_minutes": 30, "restore_minutes": null })
    );
    assert!(by_title("Berat")["clock"]["restore"].is_null());
    assert!(
        by_title("Ringan")["clock"]["respond"].is_null(),
        "another severity got a clock it was not given"
    );
    assert_eq!(audits("integrations.sla_targets_set").await.len(), 1);

    // Out of range is refused, a severity that is not one is not found, and empty clears the target.
    for minutes in [json!(0), json!(525_601), json!(1.5)] {
        let response = send(
            &app,
            &staff.manager,
            "put",
            "/integrations/sla-targets/S2",
            json!({ "respond_minutes": minutes }),
        )
        .await;
        response.assert_status(422);
    }
    send(
        &app,
        &staff.manager,
        "put",
        "/integrations/sla-targets/S9",
        json!({ "respond_minutes": 5 }),
    )
    .await
    .assert_status(404);
    send(
        &app,
        &staff.manager,
        "put",
        "/integrations/sla-targets/S1",
        json!({ "respond_minutes": null, "restore_minutes": null }),
    )
    .await
    .assert_redirect();
    let cleared = props(&page(&app, &staff.manager, "/integrations/incidents").await);
    assert!(
        cleared["incidents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one["clock"]["respond"].is_null())
    );
}

#[laravel::test(app = create)]
async fn the_page_of_accounting_deliveries_leads_to_the_queue_and_keeps_its_own_work(app: Application) {
    let staff = Staff::open(&app).await;

    open(&app, &staff.manager, "/integrations/deliveries")
        .await
        .assert_ok()
        .assert_inertia()
        .component("integrations/Deliveries");
    let source =
        std::fs::read_to_string("resources/js/domains/integrations/pages/integrations/Deliveries.vue").unwrap();
    assert!(
        source.contains("integrationsRoutes.deadLetters"),
        "the page does not lead to the queue"
    );
    assert!(source.contains("deliveries"), "the page lost its own list");
}

/// A delivery that failed, of this event, whose envelope carries this payload.
async fn failed_delivery_of(subscription: u64, event_id: &str, event: &str, body: Value) -> u64 {
    let (event_id, event) = (event_id.to_owned(), event.to_owned());
    here(async |tenant| {
        insert!(WebhookDeliveryRow {
            tenant_id: tenant.id,
            subscription_id: subscription,
            event_id: event_id.clone(),
            event_name: event.clone(),
            body: json!({ "event_id": event_id, "name": event, "payload": body }).to_string(),
            status: "failed".to_owned(),
            attempts: 6,
            resends: 0,
            failed_at: Some(now()),
            last_error: Some("Penerima menjawab HTTP 500".to_owned()),
        })
        .await
        .unwrap()
        .id
    })
    .await
}

#[laravel::test(app = create)]
async fn the_page_of_one_failed_item_shows_only_the_keys_the_catalog_promises(app: Application) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.ats.*", "hrms.timeoff.*"]).await;
    let operational = failed_delivery_of(
        sub.id,
        "evt-1",
        "hrms.ats.requisition_opened.v1",
        json!({
            "requisition_id": 3, "number": "REQ-3", "status": "open", "headcount": 2,
            "catatan_internal": BODY_MARKER, "signature": "t=1,v1=abcdef", "secret": NEW_SECRET
        }),
    )
    .await;
    let personal = failed_delivery_of(
        sub.id,
        "evt-2",
        "hrms.timeoff.approved.v1",
        json!({
            "request_id": 9, "employee_id": 7, "leave_type_id": 2, "starts_on": "2026-12-14", "days": 2,
            "alasan": BODY_MARKER
        }),
    )
    .await;

    let shown = page(
        &app,
        &staff.manager,
        &format!("/integrations/dead-letters/webhook/{operational}"),
    )
    .await;
    assert_eq!(shown.page().component, "integrations/DeadLetter");
    let found = props(&shown);
    assert_eq!(found["source"], "webhook");
    assert_eq!(found["id"], json!(operational));
    assert_eq!(found["item"]["event"], "hrms.ats.requisition_opened.v1");
    assert_eq!(found["item"]["error"], "Penerima menjawab HTTP 500");
    assert_eq!(
        found["item"]["content"],
        json!({ "requisition_id": 3, "number": "REQ-3", "status": "open", "headcount": 2 })
    );
    // What it was not promised is not in the props, neither as a key nor as a value.
    let said = text_of(&shown);
    for banned in [
        BODY_MARKER,
        "catatan_internal",
        "signature",
        "t=1,v1=abcdef",
        NEW_SECRET,
        SECRET,
    ] {
        assert!(!said.contains(banned), "the page carries {banned}");
    }
    let mut keys = BTreeSet::new();
    keys_of(&found["item"], &mut keys);
    for banned in [
        "body",
        "payload",
        "secret",
        "signing_secret",
        "sealed_secret",
        "signature",
        "headers",
    ] {
        assert!(!keys.contains(banned), "the item has a key called {banned}: {keys:?}");
    }

    // An event about a person shows what points at a record, and withholds the rest.
    let seen = props(
        &page(
            &app,
            &staff.manager,
            &format!("/integrations/dead-letters/webhook/{personal}"),
        )
        .await,
    );
    assert_eq!(
        seen["item"]["content"],
        json!({
            "request_id": 9, "employee_id": 7, "leave_type_id": "[disembunyikan]",
            "starts_on": "[disembunyikan]", "days": "[disembunyikan]"
        })
    );
    assert!(
        !text_of(
            &page(
                &app,
                &staff.manager,
                &format!("/integrations/dead-letters/webhook/{personal}")
            )
            .await
        )
        .contains(BODY_MARKER)
    );
}

#[laravel::test(app = create)]
async fn the_page_of_one_failed_item_is_for_whoever_manages_integrations_and_for_what_is_still_failed(
    app: Application,
) {
    let staff = Staff::open(&app).await;
    let sub = register(URL_A, &["hrms.ats.*"]).await;
    let letter = failed_delivery_of(
        sub.id,
        "evt-1",
        "hrms.ats.requisition_opened.v1",
        json!({ "requisition_id": 3 }),
    )
    .await;
    let path = format!("/integrations/dead-letters/webhook/{letter}");

    open(&app, &staff.outsider, &path).await.assert_status(403);
    open(&app, &staff.manager, &path).await.assert_ok();
    open(&app, &staff.manager, "/integrations/dead-letters/webhook/999999")
        .await
        .assert_status(404);
    open(
        &app,
        &staff.manager,
        &format!("/integrations/dead-letters/tidak-ada/{letter}"),
    )
    .await
    .assert_status(404);

    // Set aside, it is no longer in the queue to look at.
    send(
        &app,
        &staff.manager,
        "delete",
        &path,
        json!({ "reason": "Tidak perlu" }),
    )
    .await
    .assert_redirect();
    open(&app, &staff.manager, &path).await.assert_status(404);
    // Reading it wrote nothing and changed nothing.
    assert_eq!(
        deliveries().await.iter().filter(|row| row.status == "failed").count(),
        0
    );
}

#[laravel::test(app = create)]
async fn the_incident_page_names_who_answered_and_never_by_number(app: Application) {
    let staff = Staff::open(&app).await;
    let first = open_incident(Severity::S2, "Webhook gudang gagal").await;
    let system = here(async |tenant| {
        PostgresIncidentRepository
            .add(
                TenantScope::of(&tenant),
                &NewIncident {
                    kind: IncidentKind::DeadLetters,
                    severity: Severity::S3,
                    title: "Antrean gagal menumpuk".to_owned(),
                    reference: None,
                    opened_by_sub: None,
                    auto_key: Some("dead_letters".to_owned()),
                    opened_at: now(),
                },
            )
            .await
            .unwrap()
    })
    .await;
    let (sari, budi) = here(async |_| (person("sub-sari").await.name, person("sub-budi").await.name)).await;
    here(async |tenant| {
        let scope = TenantScope::of(&tenant);
        PostgresIncidentRepository
            .acknowledge(scope, first, "sub-budi", now())
            .await
            .unwrap();
        PostgresIncidentRepository
            .resolve(scope, first, "sub-sari", "Penerima pulih", now())
            .await
            .unwrap();
        PostgresIncidentRepository
            .acknowledge(scope, system, "sub-sari", now())
            .await
            .unwrap();
    })
    .await;
    let incident_of = |found: &Value, title: &str| {
        found["incidents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["title"] == title)
            .cloned()
            .expect("listed")
    };

    let shown = page(&app, &staff.manager, "/integrations/incidents").await;
    let found = props(&shown);
    let mine = incident_of(&found, "Webhook gudang gagal");
    assert_eq!(mine["opened_by"], json!(sari));
    assert_eq!(mine["responded_by"], json!(budi));
    assert_eq!(mine["resolved_by"], json!(sari));
    let automatic = incident_of(&found, "Antrean gagal menumpuk");
    assert_eq!(automatic["automatic"], true);
    assert_eq!(automatic["opened_by"], Value::Null);
    assert_eq!(automatic["responded_by"], json!(sari));
    assert_eq!(automatic["resolved_by"], Value::Null);

    // Nobody is named by the platform's number, here or anywhere else on the page.
    let mut keys = BTreeSet::new();
    keys_of(&found, &mut keys);
    for banned in [
        "opened_by_sub",
        "responded_by_sub",
        "resolved_by_sub",
        "sub",
        "user_id",
        "actor_sub",
    ] {
        assert!(!keys.contains(banned), "the page has a prop called {banned}: {keys:?}");
    }
    assert!(!text_of(&shown).contains("sub-sari") && !text_of(&shown).contains("sub-budi"));

    // An account that was deleted since is a fixed sentence and not an error.
    here(async |_| {
        update!(crate::shared::auth::User::query().filter(crate::shared::auth::User::sub.eq("sub-budi")) {
            deleted_at: Some(now()),
        })
        .await
        .unwrap();
    })
    .await;
    let after = props(&page(&app, &staff.manager, "/integrations/incidents").await);
    let mine = incident_of(&after, "Webhook gudang gagal");
    assert_eq!(mine["responded_by"], "Akun sudah dihapus");
    assert_eq!(mine["opened_by"], json!(sari));
    assert!(!serde_json::to_string(&after).unwrap().contains(&budi));
}
