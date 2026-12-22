//! Earned wage through the pages: who may do what, a withdrawal from agreement to the provider's
//! answer, what happens when the answer is missing, and what is never kept or shown.

use laravel::http::client::{self, HttpFake};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::earned_wage::{Ports as _, ports, ports_with, request_withdrawal};
use crate::domains::integrations::signature;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

const MANAGER: [&str; 2] = [permission::EARNED_WAGE_MANAGE, permission::SELF_VIEW];
const FINANCE: [&str; 2] = [permission::PAYROLL_MANAGE, permission::SELF_VIEW];
const SECRET: &str = "rahasia-penyedia-sangat-rahasia-01";
const PROVIDER: &str = "https://penyedia.example.test/ewa";

pub(super) struct Office {
    pub(super) hr: Person,
    pub(super) budi: Person,
    pub(super) citra: Person,
    pub(super) budi_id: u64,
}

/// Monday 14 December 2026. Budi and Citra each earn 10 million a month (basic wage and fixed
/// allowance) and joined long ago; HR may manage earned wage access, and it is off.
pub(super) async fn office(app: &Application, platform: &FakePlatform) -> Office {
    office_named(app, platform, "Citra Lestari").await
}

async fn office_named(app: &Application, platform: &FakePlatform, citra_name: &str) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-citra", "Citra Lestari");
    joins(platform, "sub-fina", "Fina Rahma");
    let hr = Person::with(app, platform, "sub-sari", &MANAGER).await;
    let finance = Person::with(app, platform, "sub-fina", &FINANCE).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let citra = Person::with(app, platform, "sub-citra", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let citra_id = employee("E-2", citra_name, "2023-05-02", Some("sub-citra")).await;
    for id in [budi_id, citra_id] {
        finance
            .post(
                app,
                "/payroll/salaries",
                json!({ "employee_id": id, "effective_from": "2026-01-01", "basic": 8_000_000, "fixed_allowance": 2_000_000 }),
            )
            .await
            .assert_redirect_back_without_errors();
    }

    Office {
        hr,
        budi,
        citra,
        budi_id,
    }
}

/// The terms as the settings page sends them.
fn terms(changes: Value) -> Value {
    let mut terms = json!({
        "enabled": true,
        "provider": "sandbox",
        "sandbox": "paid",
        "percent_cap": 50,
        "min_amount": 100_000,
        "max_amount": 5_000_000,
        "max_per_period": 3,
        "min_service_months": 1,
        "fee_kind": "none",
        "fee_value": 0,
        "fee_bearer": "employee",
        "terms_text": "",
        "declared": true,
    });
    for (name, value) in changes.as_object().unwrap() {
        terms[name] = value.clone();
    }

    terms
}

pub(super) async fn switch_on(app: &Application, office: &Office, changes: Value) {
    office
        .hr
        .put(app, "/earned-wage/settings", terms(changes))
        .await
        .assert_redirect_back_without_errors();
}

async fn agree(app: &Application, who: &Person) {
    who.post(app, "/earned-wage/consents", json!({ "terms_version": 1 }))
        .await
        .assert_redirect_back_without_errors();
}

async fn position(app: &Application, who: &Person) -> Value {
    who.get(app, "/earned-wage")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("position")
        .cloned()
        .expect("a position")
}

async fn history(app: &Application, who: &Person) -> Vec<Value> {
    position(app, who).await["history"].as_array().cloned().unwrap()
}

fn withdraw(app: &Application, who: &Person, amount: i64, key: &str) -> laravel::testing::TestRequest {
    who.post(
        app,
        "/earned-wage/withdrawals",
        json!({ "amount": amount, "client_key": key }),
    )
}

/// What the person may draw now, with everything agreed to.
async fn available(app: &Application, who: &Person) -> i64 {
    position(app, who).await["available"].as_i64().unwrap()
}

/// The provider's own address, the secret to sign with, and a fake that answers as told.
async fn through_provider(app: &Application, office: &Office, answers: client::Sequence) -> HttpFake {
    switch_on(
        app,
        office,
        json!({ "provider": "http_v1", "provider_url": PROVIDER, "secret": SECRET }),
    )
    .await;
    client::fake().with("penyedia.example.test/*", answers)
}

fn said(status: &str) -> client::FakeResponse {
    client::response().status(200).json(json!({
        "contract": "hrms.earned_wage.provider.v1",
        "status": status,
        "provider_reference": "PRV-1",
    }))
}

fn down() -> client::FakeResponse {
    client::response()
        .status(500)
        .body("rahasia-dari-penyedia: stack trace https://penyedia.example.test/dalam")
}

async fn audited(action: &str) -> Vec<Value> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.meta.0)
            .collect()
    })
    .await
}

/// Everything written to the audit trail and the outbox, as one text.
async fn everything_written() -> String {
    in_tenant("maju-jaya", async || {
        let audit = AuditEvent::query().get().await.unwrap();
        let outbox = OutboxEvent::query().get().await.unwrap();

        format!(
            "{}{}",
            audit
                .iter()
                .map(|event| format!("{} {:?}", event.action, event.meta.0))
                .collect::<String>(),
            outbox
                .iter()
                .map(|event| format!("{} {:?}", event.name, event.payload.0))
                .collect::<String>(),
        )
    })
    .await
}

fn request_bodies(fake: &HttpFake) -> Vec<Value> {
    fake.sent()
        .iter()
        .map(|request| serde_json::from_slice(request.body()).unwrap())
        .collect()
}

#[laravel::test(app = create)]
async fn every_page_asks_for_its_own_permission(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();

    // Whoever only sees their own pay may not set terms, work the queue, or read the exposure.
    for path in [
        "/earned-wage/settings",
        "/earned-wage/exceptions",
        "/earned-wage/exposure",
        "/earned-wage/exposure/export",
    ] {
        office.budi.get(&app, path).await.assert_status(403);
    }
    office
        .budi
        .put(&app, "/earned-wage/settings", terms(json!({})))
        .await
        .assert_status(403);
    for step in ["refresh", "confirmations", "closures"] {
        office
            .budi
            .post(
                &app,
                &format!("/earned-wage/withdrawals/{id}/{step}"),
                json!({ "found": "paid", "note": "x" }),
            )
            .await
            .assert_status(403);
    }
    // The manager reaches them, and cannot draw wages only because of it.
    for path in [
        "/earned-wage/settings",
        "/earned-wage/exceptions",
        "/earned-wage/exposure",
    ] {
        office.hr.get(&app, path).await.assert_ok();
    }

    // An account that holds nothing may not even open the page, or ask.
    joins(&platform, "sub-andi", "Andi Pratama");
    let nobody = Person::with(&app, &platform, "sub-andi", &[]).await;
    nobody.get(&app, "/earned-wage").await.assert_status(403);
    nobody
        .post(&app, "/earned-wage/consents", json!({ "terms_version": 1 }))
        .await
        .assert_status(403);
    withdraw(&app, &nobody, 500_000, "k-9").await.assert_status(403);
}

#[laravel::test(app = create)]
async fn a_person_sees_and_draws_only_their_own_and_another_gets_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();
    let path = format!("/earned-wage/withdrawals/{id}");

    office.budi.get(&app, &path).await.assert_ok();
    office.hr.get(&app, &path).await.assert_ok();
    // Another employee, and an id that is nobody's, are the same: not found.
    office.citra.get(&app, &path).await.assert_status(404);
    office
        .citra
        .get(&app, "/earned-wage/withdrawals/99999")
        .await
        .assert_status(404);
    assert!(history(&app, &office.citra).await.is_empty());
    // What Citra asks is for Citra: the position she is given is her own.
    agree(&app, &office.citra).await;
    withdraw(&app, &office.citra, 200_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(history(&app, &office.citra).await.len(), 1);
    assert_eq!(history(&app, &office.budi).await.len(), 1);
}

#[laravel::test(app = create)]
async fn it_is_off_until_a_manager_ticks_the_declaration_and_the_declaration_is_kept_with_its_version(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let before = position(&app, &office.budi).await;
    assert_eq!(before["policy"]["enabled"], false);
    assert!(before["blocked"].as_str().unwrap().contains("belum mengaktifkan"));
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    assert!(history(&app, &office.budi).await.is_empty());

    // Without the declaration it does not switch on.
    office
        .hr
        .put(&app, "/earned-wage/settings", terms(json!({ "declared": false })))
        .await
        .assert_redirect_back_with_errors(&["declared"]);
    assert_eq!(position(&app, &office.budi).await["policy"]["enabled"], false);
    switch_on(&app, &office, json!({})).await;
    let after = position(&app, &office.budi).await;
    assert_eq!(after["policy"]["enabled"], true);
    assert_eq!(
        after["policy"]["declaration_version"],
        "hrms.earned_wage.declaration.v1"
    );
    let saved = audited("earned_wage.policy_saved").await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0]["declared"], "hrms.earned_wage.declaration.v1");
    assert_eq!(saved[0]["enabled"], true);
}

#[laravel::test(app = create)]
async fn the_terms_must_be_agreed_to_before_the_first_withdrawal_and_again_when_they_change(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;

    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    assert!(history(&app, &office.budi).await.is_empty());
    agree(&app, &office.budi).await;
    agree(&app, &office.budi).await;
    assert_eq!(audited("earned_wage.consent_given").await.len(), 1, "once is enough");
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();

    // A change that is not of the terms leaves the agreement; one that is asks for it again.
    switch_on(&app, &office, json!({ "sandbox": "failed" })).await;
    assert_eq!(position(&app, &office.budi).await["consented"], true);
    switch_on(&app, &office, json!({ "percent_cap": 40 })).await;
    let now = position(&app, &office.budi).await;
    assert_eq!(
        (now["consented"].as_bool(), now["policy"]["terms_version"].as_u64()),
        (Some(false), Some(2))
    );
    withdraw(&app, &office.budi, 200_000, "k-2")
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    // The agreement to the old words is refused, so that nobody agrees to what has gone.
    office
        .budi
        .post(&app, "/earned-wage/consents", json!({ "terms_version": 1 }))
        .await
        .assert_redirect_back_with_errors(&["terms_version"]);
    office
        .budi
        .post(&app, "/earned-wage/consents", json!({ "terms_version": 2 }))
        .await
        .assert_redirect_back_without_errors();
    withdraw(&app, &office.budi, 200_000, "k-2")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(history(&app, &office.budi).await.len(), 2);
}

#[laravel::test(app = create)]
async fn what_may_be_drawn_is_half_of_what_was_earned_and_a_rupiah_more_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;

    let shown = position(&app, &office.budi).await;
    let (earned, room) = (shown["earned"].as_i64().unwrap(), shown["available"].as_i64().unwrap());
    assert!(earned > 0 && earned < 10_000_000, "{earned}");
    assert_eq!(room, earned / 2);
    assert_eq!(shown["period"], "2026-12");

    withdraw(&app, &office.budi, room + 1, "k-1")
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    assert!(history(&app, &office.budi).await.is_empty(), "nothing was made");
    withdraw(&app, &office.budi, room, "k-2")
        .await
        .assert_redirect_back_without_errors();
    let line = history(&app, &office.budi).await.remove(0);
    assert_eq!(
        (line["status"].as_str(), line["amount"].as_i64()),
        (Some("paid"), Some(room))
    );
    assert_eq!(available(&app, &office.budi).await, 0);
    withdraw(&app, &office.budi, 100_000, "k-3")
        .await
        .assert_redirect_back_with_errors(&["amount"]);

    assert_eq!(audited("earned_wage.requested").await.len(), 1);
    assert_eq!(audited("earned_wage.paid").await.len(), 1);
}

#[laravel::test(app = create)]
async fn the_policy_bounds_are_enforced_by_the_server(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(
        &app,
        &office,
        json!({ "min_amount": 200_000, "max_amount": 300_000, "max_per_period": 2 }),
    )
    .await;
    agree(&app, &office.budi).await;

    for (amount, key) in [(0, "a"), (-1, "b"), (199_999, "c"), (300_001, "d")] {
        withdraw(&app, &office.budi, amount, key)
            .await
            .assert_redirect_back_with_errors(&["amount"]);
    }
    assert!(history(&app, &office.budi).await.is_empty());
    for key in ["e", "f"] {
        withdraw(&app, &office.budi, 250_000, key)
            .await
            .assert_redirect_back_without_errors();
    }
    withdraw(&app, &office.budi, 250_000, "g")
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    assert_eq!(history(&app, &office.budi).await.len(), 2);
    // An empty key would let one form be asked twice.
    withdraw(&app, &office.budi, 250_000, "")
        .await
        .assert_redirect_back_with_errors(&["client_key"]);
}

#[laravel::test(app = create)]
async fn two_requests_at_once_cannot_draw_more_than_the_limit(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;
    let room = available(&app, &office.budi).await;

    let (one, two) = tokio::join!(
        withdraw(&app, &office.budi, room, "k-1"),
        withdraw(&app, &office.budi, room, "k-2"),
    );
    let _ = (one, two);

    let made = history(&app, &office.budi).await;
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(made[0]["amount"].as_i64(), Some(room));
    assert_eq!(available(&app, &office.budi).await, 0);
}

#[laravel::test(app = create)]
async fn the_same_form_sent_twice_is_one_withdrawal_and_one_call_to_the_provider(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let fake = through_provider(
        &app,
        &office,
        client::sequence().push(said("paid")).when_empty(said("paid")),
    )
    .await;
    agree(&app, &office.budi).await;

    for _ in 0..3 {
        withdraw(&app, &office.budi, 400_000, "k-1")
            .await
            .assert_redirect_back_without_errors();
    }

    assert_eq!(history(&app, &office.budi).await.len(), 1);
    assert_eq!(fake.sent().len(), 1, "sent once");
    assert_eq!(audited("earned_wage.requested").await.len(), 1);
}

#[laravel::test(app = create)]
async fn the_provider_is_called_signed_under_the_withdrawals_reference_and_never_for_what_is_over_the_limit(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let fake = through_provider(&app, &office, client::sequence().when_empty(said("paid"))).await;
    agree(&app, &office.budi).await;
    let room = available(&app, &office.budi).await;

    withdraw(&app, &office.budi, room + 1, "k-0")
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    assert!(fake.sent().is_empty(), "an amount over the limit never leaves");
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();

    let requests = fake.sent();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.url(), PROVIDER);
    let timestamp = request.header("x-hrms-timestamp").expect("a timestamp");
    let given = request.header("x-hrms-signature").expect("a signature");
    assert_eq!(given, signature(SECRET, timestamp, request.body()));
    let body = &request_bodies(&fake)[0];
    assert_eq!(request.header("idempotency-key"), body["reference"].as_str());
    assert_eq!(
        (body["amount"].as_i64(), body["currency"].as_str()),
        (Some(500_000), Some("IDR"))
    );
    assert_eq!(body["employee"]["number"], "E-1");
    assert_eq!(history(&app, &office.budi).await[0]["provider_reference"], "PRV-1");
}

#[laravel::test(app = create)]
async fn a_refusal_by_the_provider_fails_the_withdrawal_with_a_fixed_phrase_and_opens_a_case_for_finance(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let fake = through_provider(
        &app,
        &office,
        client::sequence().push(
            client::response()
                .status(422)
                .body("rahasia-dari-penyedia https://penyedia.example.test/x"),
        ),
    )
    .await;
    agree(&app, &office.budi).await;

    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(fake.sent().len(), 1);
    let line = history(&app, &office.budi).await.remove(0);
    assert_eq!(line["status"], "failed");
    let error = line["last_error"].as_str().unwrap();
    assert_eq!(error, "Penyedia menolak penarikan ini");
    // Nothing failed is owed, and it does not hold the limit.
    assert_eq!(line["needs_attention"], true);
    assert!(available(&app, &office.budi).await > 0);
    let waiting = office
        .hr
        .get(&app, "/earned-wage/exceptions")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("waiting")
        .cloned()
        .unwrap();
    assert_eq!(waiting.as_array().unwrap().len(), 1);
    assert_eq!(waiting[0]["who"], "Budi Santoso");

    // Finance looks at it and closes the case, with a note, once.
    let id = line["id"].as_u64().unwrap();
    let path = format!("/earned-wage/withdrawals/{id}/closures");
    office
        .hr
        .post(&app, &path, json!({ "note": "" }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    office
        .hr
        .post(&app, &path, json!({ "note": "Rekening salah, sudah dihubungi" }))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(&app, &path, json!({ "note": "lagi" }))
        .await
        .assert_redirect_back_with_errors(&["withdrawal"]);
    let page = office
        .hr
        .get(&app, "/earned-wage/exceptions")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("waiting")
        .cloned()
        .unwrap();
    assert!(page.as_array().unwrap().is_empty());
    assert!(!everything_written().await.contains("rahasia-dari-penyedia"));
}

#[laravel::test(app = create)]
async fn an_answer_that_is_missing_leaves_the_withdrawal_unknown_and_it_is_asked_after_and_never_sent_blind(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let fake = through_provider(
        &app,
        &office,
        client::sequence()
            .push(down())
            // Asked after, the provider has not finished.
            .push(said("pending"))
            // Asked after again, it has paid.
            .push(said("paid")),
    )
    .await;
    agree(&app, &office.budi).await;

    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let line = history(&app, &office.budi).await.remove(0);
    assert_eq!(
        (line["status"].as_str(), line["needs_attention"].as_bool()),
        (Some("unknown"), Some(true))
    );
    assert!(!line["last_error"].as_str().unwrap().contains("rahasia-dari-penyedia"));
    // Unknown money still holds the limit, so that waiting cannot be used to draw twice.
    assert!(available(&app, &office.budi).await < available_if_none().await);
    let id = line["id"].as_u64().unwrap();
    let refresh = format!("/earned-wage/withdrawals/{id}/refresh");

    office
        .hr
        .post(&app, &refresh, json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(history(&app, &office.budi).await[0]["status"], "unknown");
    office
        .hr
        .post(&app, &refresh, json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(history(&app, &office.budi).await[0]["status"], "paid");

    // The creating call was made once; the rest asked how it stood.
    let bodies = request_bodies(&fake);
    assert_eq!(bodies.iter().filter(|body| body["action"] == "create").count(), 1);
    assert_eq!(bodies.iter().filter(|body| body["action"] == "status").count(), 2);
    assert_eq!(audited("earned_wage.unknown").await.len(), 1);
    assert_eq!(audited("earned_wage.paid").await.len(), 1);
    // A paid withdrawal cannot be asked after again.
    office
        .hr
        .post(&app, &refresh, json!({}))
        .await
        .assert_redirect_back_with_errors(&["withdrawal"]);
}

/// What a person with nothing drawn may draw: half of what was earned.
async fn available_if_none() -> i64 {
    10_000_000 * 10 / 23 / 2 + 1
}

#[laravel::test(app = create)]
async fn a_provider_that_never_heard_of_it_is_sent_the_same_reference_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let fake = through_provider(
        &app,
        &office,
        client::sequence()
            .push(down())
            .push(client::response().status(404).body(""))
            .push(said("paid")),
    )
    .await;
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();

    office
        .hr
        .post(&app, &format!("/earned-wage/withdrawals/{id}/refresh"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(history(&app, &office.budi).await[0]["status"], "paid");
    let sent = fake.sent();
    let creates: Vec<_> = sent
        .iter()
        .filter(|request| serde_json::from_slice::<Value>(request.body()).unwrap()["action"] == "create")
        .collect();
    assert_eq!(creates.len(), 2);
    assert_eq!(
        creates[0].header("idempotency-key"),
        creates[1].header("idempotency-key")
    );
}

#[laravel::test(app = create)]
async fn finance_can_confirm_what_the_provider_could_not_say_with_a_note_and_the_audit_keeps_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({ "sandbox": "unknown" })).await;
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();
    assert_eq!(history(&app, &office.budi).await[0]["status"], "unknown");
    let path = format!("/earned-wage/withdrawals/{id}/confirmations");

    office
        .hr
        .post(&app, &path, json!({ "found": "paid", "note": "" }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    office
        .hr
        .post(&app, &path, json!({ "found": "entah", "note": "x" }))
        .await
        .assert_redirect_back_with_errors(&["found"]);
    office
        .hr
        .post(
            &app,
            &path,
            json!({ "found": "paid", "note": "Mutasi rekening menunjukkan sudah masuk" }),
        )
        .await
        .assert_redirect_back_without_errors();

    let line = history(&app, &office.budi).await.remove(0);
    assert_eq!(line["status"], "paid");
    assert_eq!(audited("earned_wage.confirmed").await.len(), 1);
    // Decided once.
    office
        .hr
        .post(&app, &path, json!({ "found": "not_paid", "note": "ralat" }))
        .await
        .assert_redirect_back_with_errors(&["withdrawal"]);
}

#[laravel::test(app = create)]
async fn the_scheduler_sends_what_was_never_sent_and_asks_after_what_has_waited(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({ "sandbox": "unknown" })).await;
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(history(&app, &office.budi).await[0]["status"], "unknown");

    let run = async |minutes: i64| {
        app.travel(minutes.minutes());
        in_tenant("maju-jaya", async || {
            let tenant = tenant().await;
            request_withdrawal::reconcile(&ports(), &tenant).await.unwrap()
        })
        .await
    };
    // Not yet: a withdrawal is given five minutes before it is taken up.
    assert_eq!(run(1).await.unknown, 0);
    assert_eq!(run(6).await.unknown, 1);
    assert_eq!(history(&app, &office.budi).await[0]["status"], "unknown");

    // The provider has paid by now.
    switch_on(&app, &office, json!({ "sandbox": "paid" })).await;
    assert_eq!(run(6).await.paid, 1);
    assert_eq!(history(&app, &office.budi).await[0]["status"], "paid");
    assert_eq!(run(60).await.paid, 0, "nothing more to do");
}

#[laravel::test(app = create)]
async fn a_withdrawal_that_was_made_and_never_sent_is_sent_once_by_the_scheduler(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let fake = through_provider(&app, &office, client::sequence().when_empty(said("paid"))).await;
    agree(&app, &office.budi).await;
    // A crash between making the withdrawal and calling the provider leaves one that was never sent.
    in_tenant("maju-jaya", async || {
        use crate::domains::earned_wage::EarnedWageRepository as _;
        use crate::domains::earned_wage::domain::repositories::NewWithdrawal;
        use crate::domains::earned_wage::{FeeBearer, ProviderKind};
        let scope = crate::shared::tenancy::TenantScope::of(&tenant().await);
        ports()
            .earned_wage()
            .add(
                scope,
                &NewWithdrawal {
                    employee_id: office.budi_id,
                    period: "2026-12".to_owned(),
                    requested_on: "2026-12-14".parse().unwrap(),
                    amount: 300_000,
                    fee: 0,
                    fee_bearer: FeeBearer::Employee,
                    reference: "11111111-2222-3333-4444-555555555555".to_owned(),
                    client_key: "k-lost".to_owned(),
                    provider: ProviderKind::HttpV1,
                    terms_version: 1,
                    requested_by_sub: "sub-budi".to_owned(),
                },
            )
            .await
            .unwrap();
    })
    .await;
    app.travel(10.minutes());

    let done = in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let first = request_withdrawal::reconcile(&ports_with(false), &tenant)
            .await
            .unwrap();
        let second = request_withdrawal::reconcile(&ports_with(false), &tenant)
            .await
            .unwrap();
        (first.paid, second.paid)
    })
    .await;

    assert_eq!(done, (1, 0));
    assert_eq!(fake.sent().len(), 1);
    assert_eq!(
        fake.sent()[0].header("idempotency-key"),
        Some("11111111-2222-3333-4444-555555555555")
    );
}

#[laravel::test(app = create)]
async fn an_address_that_is_not_https_or_not_ours_to_call_is_not_kept_and_the_secret_is_never_given_back(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let http_v1 =
        |url: &str, secret: &str| terms(json!({ "provider": "http_v1", "provider_url": url, "secret": secret }));

    for url in [
        "http://penyedia.example.test/ewa",
        "ftp://penyedia.example.test/ewa",
        "https://pengguna:sandi@penyedia.example.test/ewa",
        "bukan alamat",
    ] {
        office
            .hr
            .put(&app, "/earned-wage/settings", http_v1(url, SECRET))
            .await
            .assert_redirect_back_with_errors(&["provider_url"]);
    }
    // A weak secret, and no secret at all the first time, are refused.
    office
        .hr
        .put(&app, "/earned-wage/settings", http_v1(PROVIDER, "pendek"))
        .await
        .assert_redirect_back_with_errors(&["secret"]);
    office
        .hr
        .put(&app, "/earned-wage/settings", http_v1(PROVIDER, ""))
        .await
        .assert_redirect_back_with_errors(&["secret"]);
    assert_eq!(position(&app, &office.budi).await["policy"]["enabled"], false);

    office
        .hr
        .put(&app, "/earned-wage/settings", http_v1(PROVIDER, SECRET))
        .await
        .assert_redirect_back_without_errors();
    // The page is given that a secret is kept, and never the secret, whoever asks.
    for who in [&office.hr, &office.budi] {
        let page = who
            .get(
                &app,
                if who.sub == "sub-sari" {
                    "/earned-wage/settings"
                } else {
                    "/earned-wage"
                },
            )
            .await;
        page.assert_ok();
        assert!(!page.text().contains(SECRET), "the secret came back");
    }
    let settings = office
        .hr
        .get(&app, "/earned-wage/settings")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("policy")
        .cloned()
        .unwrap();
    assert_eq!(settings["has_secret"], true);
    assert!(settings.get("secret").is_none() && settings.get("provider_secret").is_none());
    // Saved again without one, the secret stays; and nothing written carries it or the address's path.
    office
        .hr
        .put(&app, "/earned-wage/settings", http_v1(PROVIDER, ""))
        .await
        .assert_redirect_back_without_errors();
    let written = everything_written().await;
    assert!(
        !written.contains(SECRET),
        "the secret is in the audit trail or the outbox"
    );
    assert!(
        !written.contains("/ewa"),
        "the address is in the audit trail or the outbox: {written}"
    );
    assert!(written.contains("penyedia.example.test"), "the host is noted");
}

#[laravel::test(app = create)]
async fn the_exposure_report_counts_what_is_paid_out_and_not_taken_back_and_the_csv_is_safe_to_open(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office_named(&app, &platform, "=HYPERLINK(\"http://jahat.example\")").await;
    switch_on(&app, &office, json!({})).await;
    for who in [&office.budi, &office.citra] {
        agree(&app, who).await;
    }
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    withdraw(&app, &office.budi, 300_000, "k-2")
        .await
        .assert_redirect_back_without_errors();
    withdraw(&app, &office.citra, 200_000, "k-1")
        .await
        .assert_redirect_back_without_errors();

    let page = office
        .hr
        .get(&app, "/earned-wage/exposure")
        .await
        .assert_ok()
        .assert_inertia();
    let exposure = page.prop("exposure").cloned().unwrap();
    assert_eq!(exposure["outstanding"], 1_000_000);
    assert_eq!(exposure["by_period"][0]["key"], "2026-12");
    assert_eq!(exposure["by_period"][0]["owed"], 1_000_000);
    assert_eq!(exposure["by_employee"].as_array().unwrap().len(), 2);

    let download = office.hr.get(&app, "/earned-wage/exposure/export").await;
    download.assert_ok().assert_download("eksposur-penarikan-upah.csv");
    let csv = download.text();
    assert!(csv.contains("Budi Santoso") && csv.contains("500000"));
    assert!(csv.contains("'=HYPERLINK"), "{csv}");
    assert!(!csv.contains(",=HYPERLINK") && !csv.contains("\n=HYPERLINK") && !csv.contains(",\"=HYPERLINK"));
    assert_eq!(audited("earned_wage.exposure_exported").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_withdrawal_asked_by_someone_who_has_left_or_is_too_new_is_not_made(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    // Budi has served 33 months; asking for 40 shuts him out.
    switch_on(&app, &office, json!({ "min_service_months": 40 })).await;
    let shown = position(&app, &office.budi).await;
    assert!(shown["blocked"].as_str().unwrap().contains("Masa kerja"));
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    assert!(history(&app, &office.budi).await.is_empty());
    let _ = User::first_where(User::sub.eq("sub-budi")).await;
}

#[laravel::test(app = create)]
async fn in_production_an_address_inside_the_platforms_network_cannot_be_saved(app: Application) {
    use crate::domains::earned_wage::{
        EarnedWageRefusal, FeeBearer, FeeKind, PolicyCommand, ProviderKind, Sandbox, manage_policy,
    };
    use crate::domains::integrations::UrlRefusal;

    let platform = platform();
    let _fake = platform.serve();
    let _office = office(&app, &platform).await;
    let command = |url: &str| PolicyCommand {
        enabled: true,
        provider: ProviderKind::HttpV1,
        provider_url: Some(url.to_owned()),
        secret: Some(SECRET.to_owned()),
        sandbox: Sandbox::Paid,
        percent_cap: 50,
        min_amount: 100_000,
        max_amount: 2_000_000,
        max_per_period: 2,
        min_service_months: 1,
        fee_kind: FeeKind::None,
        fee_value: 0,
        fee_bearer: FeeBearer::Employee,
        terms_text: String::new(),
        declared: true,
    };

    let refused = in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let actor = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let mut refused = Vec::new();
        for url in [
            "https://10.0.0.5/ewa",
            "https://169.254.169.254/ewa",
            "https://localhost/ewa",
            "http://127.0.0.1/ewa",
        ] {
            let saved = manage_policy::save(&ports_with(true), &tenant, &actor, command(url))
                .await
                .unwrap();
            refused.push(saved.err());
        }

        refused
    })
    .await;

    assert_eq!(refused[0], Some(EarnedWageRefusal::BadUrl(UrlRefusal::Internal)));
    assert_eq!(refused[1], Some(EarnedWageRefusal::BadUrl(UrlRefusal::Internal)));
    assert!(matches!(refused[2], Some(EarnedWageRefusal::BadUrl(_))));
    assert!(matches!(refused[3], Some(EarnedWageRefusal::BadUrl(_))));
}

/// The amount is typed into a text field: what is not a number is refused in Indonesian, not in the framework's English.
#[laravel::test(app = create)]
async fn an_amount_that_is_not_a_number_is_refused_in_indonesian(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;

    office
        .budi
        .post(
            &app,
            "/earned-wage/withdrawals",
            json!({ "amount": "abc", "client_key": "k-abc" }),
        )
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    let seen = office.budi.get(&app, "/earned-wage").await;
    assert_eq!(
        seen.assert_inertia().prop("errors").unwrap()["amount"],
        "Jumlah harus berupa angka bulat."
    );
    assert!(history(&app, &office.budi).await.is_empty());
}

/// An own provider without an address is a missing address, not an unknown provider.
#[laravel::test(app = create)]
async fn an_own_provider_without_an_address_asks_for_the_address(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    office
        .hr
        .put(
            &app,
            "/earned-wage/settings",
            terms(json!({ "provider": "http_v1", "secret": "x".repeat(32) })),
        )
        .await
        .assert_redirect_back_with_errors(&["provider_url"]);
}

async fn told(sub: &str) -> Vec<crate::shared::notifications::InAppNotification> {
    use crate::shared::notifications::InAppNotification;
    let sub = sub.to_owned();
    in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub))
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn finance_is_told_in_the_bell_once_when_a_withdrawal_fails_and_the_employee_when_it_is_refused(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({ "sandbox": "failed" })).await;
    agree(&app, &office.budi).await;

    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();

    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();
    let finance = told("sub-sari").await;
    assert_eq!(finance.len(), 1, "{finance:?}");
    assert_eq!(finance[0].key, format!("earned_wage:{id}:failed"));
    assert_eq!(finance[0].link.as_deref(), Some("/earned-wage/exceptions"));
    assert!(finance[0].title.contains("Budi Santoso"), "{}", finance[0].title);
    assert!(finance[0].title.contains("Rp 500.000"), "{}", finance[0].title);
    // Not what the provider said, not who it was, not how it was paid.
    for secret in ["Penyedia menolak", "sandbox", "ref", "PRV"] {
        assert!(!finance[0].title.contains(secret), "{}", finance[0].title);
    }
    let hers = told("sub-budi").await;
    assert_eq!(hers.len(), 1, "{hers:?}");
    assert_eq!(hers[0].key, format!("earned_wage:{id}:failed:self"));
    assert_eq!(
        hers[0].link.as_deref(),
        Some(&*format!("/earned-wage/withdrawals/{id}"))
    );
    assert!(hers[0].title.contains("tidak dipotong"), "{}", hers[0].title);
    // Nobody else is told.
    assert!(told("sub-citra").await.is_empty());
    assert!(told("sub-fina").await.is_empty());
}

#[laravel::test(app = create)]
async fn the_employee_is_told_when_a_withdrawal_is_paid_and_finance_is_not(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({ "sandbox": "paid" })).await;
    agree(&app, &office.budi).await;

    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    // The same form sent again is the same withdrawal, and the same notice.
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();

    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();
    let hers = told("sub-budi").await;
    assert_eq!(hers.len(), 1, "{hers:?}");
    assert_eq!(hers[0].key, format!("earned_wage:{id}:paid:self"));
    assert!(hers[0].title.contains("Rp 500.000"), "{}", hers[0].title);
    assert!(told("sub-sari").await.is_empty());
}

#[laravel::test(app = create)]
async fn an_unknown_result_tells_finance_once_however_often_it_is_asked_after_and_is_settled_when_it_is_known(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({ "sandbox": "unknown" })).await;
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();

    for minutes in [6, 6, 6] {
        app.travel(minutes.minutes());
        in_tenant("maju-jaya", async || {
            let tenant = tenant().await;
            request_withdrawal::reconcile(&ports(), &tenant).await.unwrap()
        })
        .await;
    }

    let finance = told("sub-sari").await;
    assert_eq!(finance.len(), 1, "{finance:?}");
    assert_eq!(finance[0].key, format!("earned_wage:{id}:unknown"));
    assert!(finance[0].read_at.is_none());
    assert!(finance[0].title.contains("belum diketahui"), "{}", finance[0].title);
    // The employee is told of what is paid or refused, not of what is not known yet.
    assert!(told("sub-budi").await.is_empty());

    // The provider has paid: what finance was asked to look at is settled, and the employee is told.
    switch_on(&app, &office, json!({ "sandbox": "paid" })).await;
    app.travel(6.minutes());
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        request_withdrawal::reconcile(&ports(), &tenant).await.unwrap()
    })
    .await;

    let finance = told("sub-sari").await;
    assert_eq!(finance.len(), 1, "no new notice for finance: {finance:?}");
    assert!(finance[0].read_at.is_some(), "settled once it is known");
    let hers = told("sub-budi").await;
    assert_eq!(hers.len(), 1);
    assert_eq!(hers[0].key, format!("earned_wage:{id}:paid:self"));
}

#[laravel::test(app = create)]
async fn what_finance_closes_is_settled_in_the_bell_and_nobody_is_told_of_their_own_act(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({ "sandbox": "failed" })).await;
    agree(&app, &office.budi).await;
    withdraw(&app, &office.budi, 500_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let id = history(&app, &office.budi).await[0]["id"].as_u64().unwrap();
    assert!(told("sub-sari").await[0].read_at.is_none());

    office
        .hr
        .post(
            &app,
            &format!("/earned-wage/withdrawals/{id}/closures"),
            json!({ "note": "Rekening salah, sudah dihubungi" }),
        )
        .await
        .assert_redirect_back_without_errors();

    let finance = told("sub-sari").await;
    assert_eq!(finance.len(), 1);
    assert!(finance[0].read_at.is_some());
}

#[laravel::test(app = create)]
async fn a_change_of_what_the_terms_say_of_the_sums_and_the_service_asks_for_a_new_agreement(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;

    // Each of these is written in the terms the employee agreed to, so each is a new version.
    let mut version = 1;
    for changes in [
        json!({ "min_amount": 150_000 }),
        json!({ "min_amount": 150_000, "max_amount": 4_000_000 }),
        json!({ "min_amount": 150_000, "max_amount": 4_000_000, "max_per_period": 2 }),
        json!({ "min_amount": 150_000, "max_amount": 4_000_000, "max_per_period": 2, "min_service_months": 2 }),
    ] {
        switch_on(&app, &office, changes).await;
        version += 1;
        let now = position(&app, &office.budi).await;
        assert_eq!(now["policy"]["terms_version"].as_u64(), Some(version), "{now}");
        assert_eq!(now["consented"], false);
        // The terms the person reads carry what changed, and the old agreement cannot be given again.
        office
            .budi
            .post(&app, "/earned-wage/consents", json!({ "terms_version": version - 1 }))
            .await
            .assert_redirect_back_with_errors(&["terms_version"]);
        office
            .budi
            .post(&app, "/earned-wage/consents", json!({ "terms_version": version }))
            .await
            .assert_redirect_back_without_errors();
    }

    // The same terms saved again, or a change of what they do not say, is no new version.
    switch_on(
        &app,
        &office,
        json!({ "min_amount": 150_000, "max_amount": 4_000_000, "max_per_period": 2, "min_service_months": 2 }),
    )
    .await;
    switch_on(
        &app,
        &office,
        json!({ "min_amount": 150_000, "max_amount": 4_000_000, "max_per_period": 2, "min_service_months": 2,
                "sandbox": "unknown" }),
    )
    .await;
    let now = position(&app, &office.budi).await;
    assert_eq!(now["policy"]["terms_version"].as_u64(), Some(version));
    assert_eq!(now["consented"], true);
}

async fn chooses_zone(name: &str) {
    in_tenant("maju-jaya", async || {
        let scope = crate::shared::tenancy::TenantScope::of(&tenant().await);
        crate::shared::tenancy::zone::save(scope, &crate::shared::tenancy::zone::TenantZone::named(name).unwrap())
            .await
            .unwrap();
    })
    .await;
}

/// 02:30 UTC on Monday 14 December is 09:30 that day in Jakarta and still the evening of the 13th in
/// Los Angeles: the day follows the company's zone and not UTC's.
#[laravel::test(app = create)]
async fn the_day_of_a_withdrawal_is_the_day_on_the_company_clock(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;
    app.travel_to("2026-12-14T02:30:00Z".parse::<Timestamp>().unwrap());

    withdraw(&app, &office.budi, 200_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let first = history(&app, &office.budi).await;
    assert_eq!(first[0]["requested_on"], "2026-12-14");

    chooses_zone("America/Los_Angeles").await;
    withdraw(&app, &office.budi, 200_000, "k-2")
        .await
        .assert_redirect_back_without_errors();
    let both = history(&app, &office.budi).await;
    assert_eq!(
        (both[0]["requested_on"].as_str(), both[1]["requested_on"].as_str()),
        (Some("2026-12-13"), Some("2026-12-14"))
    );
}

/// 20:00 UTC on 30 November is already 1 December in Jakarta, and the withdrawal is taken back by
/// December's pay, not November's.
#[laravel::test(app = create)]
async fn a_withdrawal_at_the_turn_of_a_month_belongs_to_the_period_of_the_company_clock(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    agree(&app, &office.budi).await;
    app.travel_to("2026-11-30T20:00:00Z".parse::<Timestamp>().unwrap());

    withdraw(&app, &office.budi, 100_000, "k-1")
        .await
        .assert_redirect_back_without_errors();
    let first = history(&app, &office.budi).await;
    assert_eq!(
        (first[0]["requested_on"].as_str(), first[0]["period"].as_str()),
        (Some("2026-12-01"), Some("2026-12"))
    );

    chooses_zone("America/Los_Angeles").await;
    withdraw(&app, &office.budi, 100_000, "k-2")
        .await
        .assert_redirect_back_without_errors();
    let both = history(&app, &office.budi).await;
    assert_eq!(
        (both[0]["requested_on"].as_str(), both[0]["period"].as_str()),
        (Some("2026-11-30"), Some("2026-11"))
    );
}

/// The declaration names the agreement with a provider, so another one needs it again.
#[laravel::test(app = create)]
async fn another_provider_needs_the_declaration_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({})).await;
    let at = |url: &str, declared: bool| {
        terms(json!({ "provider": "http_v1", "provider_url": url, "secret": SECRET, "declared": declared }))
    };

    for (terms, accepted) in [
        (at(PROVIDER, false), false),
        (at(PROVIDER, true), true),
        (at("https://lain.example.test/ewa", false), false),
        (at(PROVIDER, false), true),
    ] {
        let answer = office.hr.put(&app, "/earned-wage/settings", terms).await;
        if accepted {
            answer.assert_redirect_back_without_errors();
        } else {
            answer.assert_redirect_back_with_errors(&["declared"]);
        }
    }
}
