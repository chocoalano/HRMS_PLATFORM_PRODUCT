//! A hand-over reaching the accounting system: sent signed after the export, acknowledged by the
//! API with a bearer token, reported when it cannot be delivered, and compared with what finance
//! acknowledged.

use laravel::http::client::{self, HttpFake};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::common::{Bridge, PERIOD, bridge, user};
use crate::domains::integrations::{
    self, DeliveryStatus, EndpointCommand, Source, deliver_events, manage_dead_letters, manage_endpoint,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::{self, permission};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::api::{body, post};
use crate::testing::fixtures::workforce::Person;
use crate::testing::fixtures::{bearers, create, in_tenant, platform, sso_tenant, tenant_id, token_of};

const PAGE: &str = "/payroll/cutoffs/2026-12";
const RECEIVER: &str = "https://akuntansi.example.test/hrms/events";
const SECRET: &str = "rahasia-penandatangan-akuntansi-01";
const TOTAL: i64 = 16_250_000;

async fn prop(app: &Application, who: &Person, path: &str, name: &str) -> Value {
    who.get(app, path)
        .await
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .cloned()
        .unwrap_or(Value::Null)
}

/// The accounting system is told about the company's hand-overs, as an administrator set it up.
async fn endpoint(office: &Bridge, active: bool) {
    office
        .within(async || {
            let actor = user("sub-sari").await;
            let command = EndpointCommand {
                url: RECEIVER.to_owned(),
                signing_secret: Some(SECRET.to_owned()),
                active,
            };
            manage_endpoint::save(&integrations::ports(), &office.tenant, &actor, command)
                .await
                .unwrap()
                .unwrap();
        })
        .await;
}

/// The period composed, locked by somebody else, and handed to finance. Its export key.
async fn handed_over(app: &Application, office: &Bridge) -> String {
    office
        .hr
        .post(app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to(PAGE);
    office
        .finance
        .post(app, &format!("{PAGE}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(app, &format!("{PAGE}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    prop(app, &office.hr, PAGE, "export").await["idempotency_key"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// What the scheduler does, `minutes` after the last time.
async fn deliver(app: &Application, office: &Bridge, minutes: i64) -> deliver_events::Delivered {
    app.travel(minutes.minutes());
    office
        .within(async || {
            deliver_events::deliver_due(&integrations::ports(), &office.tenant)
                .await
                .unwrap()
        })
        .await
}

async fn delivery_status(office: &Bridge, key: &str) -> Option<DeliveryStatus> {
    office
        .within(async || {
            deliver_events::delivery_of(&integrations::ports(), TenantScope::of(&office.tenant), key)
                .await
                .unwrap()
                .map(|delivery| delivery.status)
        })
        .await
}

/// The platform answers bearer tokens, and the accounting system answers as told.
fn world(answers: client::Sequence) -> HttpFake {
    bearers().with("akuntansi.example.test/*", answers)
}

fn ok() -> client::FakeResponse {
    client::response().status(200).json(json!({ "received": true }))
}

fn down() -> client::FakeResponse {
    client::response().status(500).body("jangan-tampilkan-ini")
}

async fn audited(action: &str) -> usize {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await
}

fn acknowledgement(key: &str) -> String {
    format!("/payroll/exports/{key}/acknowledgement")
}

#[laravel::test(app = create)]
async fn a_hand_over_is_sent_signed_with_what_finance_needs_to_acknowledge_it(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    endpoint(&office, true).await;
    let key = handed_over(&app, &office).await;
    let fake = world(client::sequence().when_empty(ok()));

    // Made in the transaction of the export, and sent by the scheduler, not by the request.
    assert_eq!(delivery_status(&office, &key).await, Some(DeliveryStatus::Pending));
    assert!(fake.sent().is_empty());
    assert_eq!(prop(&app, &office.hr, PAGE, "delivery").await["status"], "pending");
    // Handing over again leaves the one delivery.
    office
        .hr
        .post(&app, &format!("{PAGE}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(deliver(&app, &office, 0).await.accepted, 1);
    let sent: Vec<_> = fake
        .sent()
        .into_iter()
        .filter(|request| request.url() == RECEIVER)
        .collect();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.header("idempotency-key"), Some(key.as_str()));
    let timestamp = request.header("x-hrms-timestamp").unwrap();
    assert_eq!(
        request.header("x-hrms-signature").unwrap(),
        integrations::signature(SECRET, timestamp, request.body())
    );
    let envelope: Value = serde_json::from_slice(request.body()).unwrap();
    assert_eq!(envelope["name"], "hrms.payroll.cutoff_exported.v1");
    assert_eq!(envelope["payload"]["total"], TOTAL);
    assert_eq!(
        envelope["payload"]["acknowledgement_path"],
        format!("/api/v1/hrms/payroll/exports/{key}/acknowledgement")
    );
    assert_eq!(envelope["payload"]["document"]["idempotency_key"], key);
    assert!(!String::from_utf8_lossy(request.body()).contains(SECRET));

    // Taken by the receiver is not acknowledged: the period still waits for finance.
    let delivery = prop(&app, &office.hr, PAGE, "delivery").await;
    assert_eq!(
        (delivery["status"].as_str(), delivery["attempts"].as_u64()),
        (Some("accepted"), Some(1))
    );
    assert_eq!(prop(&app, &office.hr, PAGE, "cutoff").await["state"], "exported");
}

#[laravel::test(app = create)]
async fn without_an_active_endpoint_the_hand_over_works_and_nothing_is_sent(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    let key = handed_over(&app, &office).await;
    assert_eq!(delivery_status(&office, &key).await, None);
    assert_eq!(prop(&app, &office.hr, PAGE, "delivery").await, Value::Null);

    // An endpoint made afterwards does not send what was handed over before it.
    endpoint(&office, true).await;
    let fake = world(client::sequence().when_empty(ok()));
    assert_eq!(deliver(&app, &office, 10).await.accepted, 0);
    assert!(fake.sent().is_empty());
}

#[laravel::test(app = create)]
async fn a_receiver_that_is_down_does_not_stop_the_hand_over_and_the_api_still_acknowledges(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    endpoint(&office, true).await;
    let fake = world(client::sequence().when_empty(down()));
    let key = handed_over(&app, &office).await;
    assert_eq!(prop(&app, &office.hr, PAGE, "cutoff").await["state"], "exported");

    deliver(&app, &office, 0).await;
    assert_eq!(delivery_status(&office, &key).await, Some(DeliveryStatus::Pending));
    let rejected = prop(&app, &office.hr, PAGE, "delivery").await;
    assert_eq!(
        (rejected["last_status"].as_i64(), rejected["status"].as_str()),
        (Some(500), Some("pending"))
    );
    assert!(!rejected.to_string().contains("jangan-tampilkan-ini"));
    // The receiver can still be told what it was waiting for, by the API.
    let done = post(
        &app,
        "sub-sari",
        &acknowledgement(&key),
        "ack-1",
        json!({ "provider_reference": "ACC-1", "total": TOTAL }),
    )
    .await;
    done.assert_ok();
    assert_eq!(
        fake.sent().iter().filter(|request| request.url() == RECEIVER).count(),
        1
    );
}

#[laravel::test(app = create)]
async fn after_six_failures_the_period_has_an_exception_which_a_sent_again_delivery_closes(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    endpoint(&office, true).await;
    let key = handed_over(&app, &office).await;
    let fake = world(client::sequence().when_empty(down()));

    deliver(&app, &office, 0).await;
    for wait in [1, 5, 30, 120, 720] {
        deliver(&app, &office, wait).await;
    }
    assert_eq!(
        fake.sent().iter().filter(|request| request.url() == RECEIVER).count(),
        6
    );
    assert_eq!(delivery_status(&office, &key).await, Some(DeliveryStatus::Failed));
    assert_eq!(audited("payroll.delivery_failed").await, 1);

    // A day has gone by since anybody signed in.
    let _web = platform.serve();
    let people = [
        permission::PAYROLL_MANAGE,
        permission::INTEGRATIONS_MANAGE,
        permission::SELF_VIEW,
    ];
    let hr = Person::with(&app, &platform, "sub-sari", &people).await;
    let exceptions = prop(&app, &hr, PAGE, "exceptions").await;
    assert_eq!(
        (exceptions[0]["kind"].as_str(), exceptions[0]["open"].as_bool()),
        (Some("delivery_failed"), Some(true))
    );
    assert_eq!(exceptions[0]["amount"], TOTAL);
    assert_eq!(prop(&app, &hr, PAGE, "delivery").await["status"], "failed");
    assert_eq!(prop(&app, &hr, PAGE, "cutoff").await["state"], "exported");
    let report = prop(&app, &hr, "/payroll/reconciliation", "report").await;
    assert_eq!(
        (
            report["open_failed_deliveries"].as_u64(),
            report["rows"][0]["delivery"]["status"].as_str()
        ),
        (Some(1), Some("failed"))
    );
    assert!(report["rows"][0]["open"][0]["kind"] == "delivery_failed");

    // Sent again from the queue, with the body and key it had, the receiver takes it and the exception closes.
    let fake = world(client::sequence().push(ok()));
    let first_body = {
        let first = office
            .within(async || {
                deliver_events::delivery_of(&integrations::ports(), TenantScope::of(&office.tenant), &key)
                    .await
                    .unwrap()
                    .unwrap()
            })
            .await;
        hr.post(
            &app,
            &format!("/integrations/deliveries/{}/resend", first.id),
            json!({}),
        )
        .await
        .assert_redirect_back_without_errors();
        first.body
    };
    assert_eq!(deliver(&app, &office, 0).await.accepted, 1);
    let sent = fake.sent();
    let again = sent.iter().find(|request| request.url() == RECEIVER).unwrap();
    assert_eq!(again.body(), first_body.as_bytes());
    assert_eq!(again.header("idempotency-key"), Some(key.as_str()));
    let exceptions = prop(&app, &hr, PAGE, "exceptions").await;
    assert_eq!(exceptions[0]["open"], false);
    assert_eq!(prop(&app, &hr, PAGE, "delivery").await["status"], "accepted");
    assert_eq!(prop(&app, &hr, PAGE, "cutoff").await["state"], "exported");
}

/// The failed delivery is in the queue of failed deliveries, with the exception it opened.
async fn given_up_on(app: &Application, office: &Bridge) -> (String, u64) {
    endpoint(office, true).await;
    let key = handed_over(app, office).await;
    let _fake = world(client::sequence().when_empty(down()));
    deliver(app, office, 0).await;
    for wait in [1, 5, 30, 120, 720] {
        deliver(app, office, wait).await;
    }
    let id = office
        .within(async || {
            deliver_events::delivery_of(&integrations::ports(), TenantScope::of(&office.tenant), &key)
                .await
                .unwrap()
                .unwrap()
                .id
        })
        .await;

    (key, id)
}

/// A day has gone by since anybody signed in: whoever looks after payroll and integrations.
async fn keeper(app: &Application, platform: &FakePlatform) -> Person {
    let people = [
        permission::PAYROLL_MANAGE,
        permission::INTEGRATIONS_MANAGE,
        permission::SELF_VIEW,
    ];

    Person::with(app, platform, "sub-sari", &people).await
}

#[laravel::test(app = create)]
async fn accounting_resend_still_clears_the_payroll_exception(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    let (_, id) = given_up_on(&app, &office).await;
    let _web = platform.serve();
    let hr = keeper(&app, &platform).await;
    assert_eq!(prop(&app, &hr, PAGE, "exceptions").await[0]["open"], true);

    office
        .within(async || {
            let actor = user("sub-sari").await;
            let ports = integrations::dead_letter_ports();
            manage_dead_letters::resend(&ports, &office.tenant, &actor, Source::Accounting, id)
                .await
                .unwrap()
                .unwrap();
        })
        .await;

    let _fake = world(client::sequence().push(ok()));
    assert_eq!(deliver(&app, &office, 0).await.accepted, 1);
    assert_eq!(prop(&app, &hr, PAGE, "exceptions").await[0]["open"], false);
    assert_eq!(prop(&app, &hr, PAGE, "delivery").await["status"], "accepted");
}

/// Setting the delivery aside does not say that finance has what the period carries.
#[laravel::test(app = create)]
async fn a_discarded_delivery_leaves_the_exception_for_finance_and_reads_as_discarded(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    let (key, id) = given_up_on(&app, &office).await;
    let _web = platform.serve();
    let hr = keeper(&app, &platform).await;

    office
        .within(async || {
            let actor = user("sub-sari").await;
            let ports = integrations::dead_letter_ports();
            manage_dead_letters::discard(
                &ports,
                &office.tenant,
                &actor,
                Source::Accounting,
                id,
                "Sudah dikirim lewat berkas",
            )
            .await
            .unwrap()
            .unwrap();
        })
        .await;

    assert_eq!(delivery_status(&office, &key).await, Some(DeliveryStatus::Discarded));
    assert_eq!(prop(&app, &hr, PAGE, "exceptions").await[0]["open"], true);
    // Set aside by a person is not called off by the system: each has its own word.
    assert_eq!(prop(&app, &hr, PAGE, "delivery").await["status"], "discarded");
    let report = prop(&app, &hr, "/payroll/reconciliation", "report").await;
    assert_eq!(report["rows"][0]["delivery"]["status"], "discarded");
    // Out of the failed queue, and told there as discarded too.
    assert_eq!(prop(&app, &hr, "/integrations/deliveries", "failed").await, 0);
    assert_eq!(
        prop(&app, &hr, "/integrations/deliveries", "deliveries").await[0]["status"],
        "discarded"
    );
    let fake = world(client::sequence().when_empty(ok()));
    assert_eq!(deliver(&app, &office, 1_000).await.accepted, 0);
    assert!(fake.sent().is_empty());
}

#[laravel::test(app = create)]
async fn opening_a_period_again_calls_off_what_was_not_delivered_and_the_old_key_is_superseded(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    endpoint(&office, true).await;
    let key = handed_over(&app, &office).await;
    let fake = world(client::sequence().when_empty(ok()));

    office
        .finance
        .post(&app, &format!("{PAGE}/reopening"), json!({ "reason": "Salah hitung" }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(delivery_status(&office, &key).await, Some(DeliveryStatus::Cancelled));
    assert_eq!(deliver(&app, &office, 10).await.accepted, 0);
    assert!(fake.sent().is_empty());

    let late = post(
        &app,
        "sub-sari",
        &acknowledgement(&key),
        "ack-1",
        json!({ "provider_reference": "ACC-1", "total": TOTAL }),
    )
    .await;
    late.assert_status(409);
    assert_eq!(body(&late)["error"]["code"], "export_superseded");
}

#[laravel::test(app = create)]
async fn the_api_acknowledges_with_the_same_rules_as_the_page(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    let key = handed_over(&app, &office).await;
    let _world = world(client::sequence().when_empty(ok()));
    let send = async |sub: &str, key: &str, reference: &str, total: i64| {
        post(
            &app,
            sub,
            &acknowledgement(key),
            "ack-1",
            json!({ "provider_reference": reference, "total": total }),
        )
        .await
    };

    // Without a token it is not known who asks; without the permission it is not allowed.
    let anonymous = app
        .post(format!("/api/v1/hrms{}", acknowledgement(&key)))
        .header("accept", "application/json")
        .json(json!({ "provider_reference": "ACC-1", "total": TOTAL }))
        .await;
    anonymous.assert_status(401);
    assert_eq!(body(&anonymous)["error"]["code"], "unauthenticated");
    let forbidden = send("sub-budi", &key, "ACC-1", TOTAL).await;
    forbidden.assert_status(403);
    assert_eq!(prop(&app, &office.hr, PAGE, "cutoff").await["state"], "exported");

    let unknown = send("sub-sari", "tidak-ada:2026-12:v1", "ACC-1", TOTAL).await;
    unknown.assert_status(404);
    assert_eq!(body(&unknown)["error"]["code"], "not_found");
    let missing = post(
        &app,
        "sub-sari",
        &acknowledgement(&key),
        "ack-1",
        json!({ "total": TOTAL }),
    )
    .await;
    missing.assert_status(422);
    assert!(body(&missing)["error"]["fields"]["provider_reference"].is_array());

    // A total that is not the snapshot's opens an exception and leaves the period exported.
    let wrong = send("sub-sari", &key, "ACC-1", TOTAL - 250_000).await;
    wrong.assert_status(409);
    assert_eq!(body(&wrong)["error"]["code"], "export_mismatch");
    assert_eq!(prop(&app, &office.hr, PAGE, "cutoff").await["state"], "exported");
    assert_eq!(
        prop(&app, &office.hr, PAGE, "exceptions").await[0]["kind"],
        "export_mismatch"
    );

    let done = send("sub-sari", &key, "ACC-1", TOTAL).await;
    done.assert_ok();
    let data = body(&done)["data"].clone();
    assert_eq!(
        (
            data["state"].as_str(),
            data["replayed"].as_bool(),
            data["total"].as_i64()
        ),
        (Some("acknowledged"), Some(false), Some(TOTAL))
    );
    assert_eq!(prop(&app, &office.hr, PAGE, "cutoff").await["state"], "acknowledged");

    // The same reference again writes nothing; another reference is refused.
    let before = audited("payroll.cutoff_acknowledged").await;
    let again = send("sub-sari", &key, "ACC-1", TOTAL).await;
    again.assert_ok();
    assert_eq!(body(&again)["data"]["replayed"], true);
    assert_eq!(audited("payroll.cutoff_acknowledged").await, before);
    let other = send("sub-sari", &key, "ACC-2", TOTAL).await;
    other.assert_status(409);
    assert_eq!(body(&other)["error"]["code"], "duplicate_acknowledgement");
}

#[laravel::test(app = create)]
async fn a_token_of_another_company_cannot_acknowledge_this_ones_hand_over(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    let key = handed_over(&app, &office).await;
    // Dewi works at another company and may manage its payroll.
    let _other = client::fake().with("sso.example.test/api/oauth/userinfo", |_: &client::Request| {
        client::response().json(json!({
            "sub": "sub-dewi",
            "aud": FakePlatform::CLIENT_ID,
            "name": "Dewi",
            "email": "dewi@example.test",
            "email_verified": true,
            "tenants": vec![sso_tenant("sentosa", "user")],
        }))
    });
    let call = async || {
        app.post(format!("/api/v1/hrms{}", acknowledgement(&key)))
            .token(token_of("sub-dewi"))
            .header("accept", "application/json")
            .header("idempotency-key", "ack-dewi-0000000")
            .json(json!({ "provider_reference": "ACC-X", "total": TOTAL }))
            .await
    };

    call().await.assert_status(403);
    // Even holding the permission there, the key is not found: it belongs to another database.
    in_tenant("sentosa", async || {
        let user = crate::shared::auth::User::first_where(crate::shared::auth::User::sub.eq("sub-dewi"))
            .await
            .unwrap()
            .unwrap();
        let tenant = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
            .await
            .unwrap()
            .unwrap();
        access::sync_access(&user, &tenant, &[], &[permission::PAYROLL_MANAGE.to_owned()])
            .await
            .unwrap();
    })
    .await;
    let found = call().await;
    found.assert_status(404);
    assert_eq!(body(&found)["error"]["code"], "not_found");
    assert_eq!(prop(&app, &office.hr, PAGE, "cutoff").await["state"], "exported");
}

#[laravel::test(app = create)]
async fn the_reconciliation_shows_what_was_handed_over_against_what_was_acknowledged(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    office
        .budi
        .get(&app, "/payroll/reconciliation")
        .await
        .assert_status(403);
    office
        .budi
        .get(&app, "/payroll/reconciliation/export")
        .await
        .assert_status(403);
    let empty = prop(&app, &office.hr, "/payroll/reconciliation", "report").await;
    assert_eq!(empty["rows"], json!([]));

    handed_over(&app, &office).await;
    office
        .hr
        .post(
            &app,
            &format!("{PAGE}/acknowledgement"),
            json!({ "reference": "=1+1", "received_total": TOTAL - 250_000 }),
        )
        .await
        .assert_redirect_back_with_errors(&["received_total"]);
    app.travel(3.days());
    let hr = Person::with(
        &app,
        &platform,
        "sub-sari",
        &[permission::PAYROLL_MANAGE, permission::SELF_VIEW],
    )
    .await;
    let report = prop(&app, &hr, "/payroll/reconciliation", "report").await;
    let row = &report["rows"][0];
    assert_eq!(
        (row["period"].as_str(), row["snapshot_total"].as_i64()),
        (Some(PERIOD), Some(TOTAL))
    );
    assert_eq!(row["difference"].as_i64().map(i64::abs), Some(250_000));
    // The sum is of sizes: a short total and an over one do not cancel each other out.
    assert_eq!(report["open_difference"], 250_000);
    assert_eq!(
        (row["open"][0]["kind"].as_str(), row["open"][0]["days"].as_i64()),
        (Some("export_mismatch"), Some(3))
    );
    assert_eq!(
        (report["open_mismatches"].as_u64(), row["oldest_days"].as_i64()),
        (Some(1), Some(3))
    );
    assert_eq!(row["delivery"], Value::Null);

    // The file is what the page shows, and a cell that a spreadsheet would run as a formula is text.
    let file = hr.get(&app, "/payroll/reconciliation/export").await;
    file.assert_ok().assert_download("selisih-akuntansi.csv");
    let csv = file.text();
    assert!(csv.contains("2026-12") && csv.contains("16250000"), "{csv}");
    // Numbers stay numbers, such as the difference of -250000; text never starts like a formula.
    let formula = |cell: &str| cell.starts_with(['=', '+', '-', '@']) && cell.parse::<i64>().is_err();
    assert!(!csv.lines().skip(1).any(|line| line.split(',').any(formula)), "{csv}");
}

#[laravel::test(app = create)]
async fn a_formula_in_the_reference_is_text_in_the_file(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    let key = handed_over(&app, &office).await;
    let _world = world(client::sequence().when_empty(ok()));
    post(
        &app,
        "sub-sari",
        &acknowledgement(&key),
        "ack-1",
        json!({ "provider_reference": "=HYPERLINK(1)", "total": TOTAL }),
    )
    .await
    .assert_ok();

    let csv = office
        .hr
        .get(&app, "/payroll/reconciliation/export")
        .await
        .assert_ok()
        .text();
    assert!(csv.contains("'=HYPERLINK(1)"), "{csv}");
    assert!(!csv.contains(",=HYPERLINK") && !csv.contains("\"=HYPERLINK"), "{csv}");
}

#[laravel::test(app = create)]
async fn a_hand_over_made_before_the_endpoint_is_sent_only_when_a_person_says_so_and_only_once(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    // Handed over while the company has no accounting endpoint: nothing is queued, and nothing is
    // queued when the endpoint is connected later either.
    let key = handed_over(&app, &office).await;
    assert_eq!(delivery_status(&office, &key).await, None);
    endpoint(&office, false).await;
    assert_eq!(delivery_status(&office, &key).await, None);
    let report = prop(&app, &office.hr, "/payroll/reconciliation", "report").await;
    assert_eq!(report["unsent"][0]["period"], "2026-12");
    assert_eq!(report["unsent"][0]["total"], TOTAL);
    assert_eq!(report["endpoint"], "inactive");

    // The endpoint is off, so nothing is sent, and the reason is given.
    office
        .hr
        .post(&app, "/payroll/reconciliation/deliveries", json!({}))
        .await
        .assert_redirect_back_with_errors(&["period"]);
    assert_eq!(delivery_status(&office, &key).await, None);
    assert_eq!(audited("payroll.deliveries_queued").await, 0);

    // Somebody without the right to keep payroll may not ask for it.
    office
        .budi
        .post(&app, "/payroll/reconciliation/deliveries", json!({}))
        .await
        .assert_status(403);

    endpoint(&office, true).await;
    office
        .hr
        .post(&app, "/payroll/reconciliation/deliveries", json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(delivery_status(&office, &key).await, Some(DeliveryStatus::Pending));
    assert_eq!(audited("payroll.deliveries_queued").await, 1);
    let report = prop(&app, &office.hr, "/payroll/reconciliation", "report").await;
    assert_eq!(report["unsent"], json!([]));

    // Asked again, it sends nothing more and writes nothing more.
    office
        .hr
        .post(&app, "/payroll/reconciliation/deliveries", json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(audited("payroll.deliveries_queued").await, 1);
    let fake = world(client::sequence().when_empty(ok()));
    assert_eq!(deliver(&app, &office, 0).await.accepted, 1);
    let sent: Vec<_> = fake
        .sent()
        .into_iter()
        .filter(|request| request.url() == RECEIVER)
        .collect();
    assert_eq!(sent.len(), 1);
    // The same hand-over under the same key, as it would have gone with the export.
    assert_eq!(sent[0].header("idempotency-key"), Some(key.as_str()));
    let envelope: Value = serde_json::from_slice(sent[0].body()).unwrap();
    assert_eq!(envelope["name"], "hrms.payroll.cutoff_exported.v1");
    assert_eq!(envelope["payload"]["total"], TOTAL);
    assert_eq!(
        envelope["payload"]["acknowledgement_path"],
        format!("/api/v1/hrms/payroll/exports/{key}/acknowledgement")
    );
    assert_eq!(envelope["payload"]["document"]["idempotency_key"], key);
    assert_eq!(envelope["payload"]["contract"], "hrms.payroll.cutoff.v1");
}

#[laravel::test(app = create)]
async fn a_hand_over_that_was_sent_with_the_export_is_not_listed_as_unsent(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let office = bridge(&app, &platform).await;
    endpoint(&office, true).await;
    let key = handed_over(&app, &office).await;

    assert_eq!(delivery_status(&office, &key).await, Some(DeliveryStatus::Pending));
    let report = prop(&app, &office.hr, "/payroll/reconciliation", "report").await;
    assert_eq!(report["unsent"], json!([]));
    office
        .hr
        .post(&app, "/payroll/reconciliation/deliveries", json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(audited("payroll.deliveries_queued").await, 0);
}
