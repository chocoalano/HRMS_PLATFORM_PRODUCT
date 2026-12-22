//! What is sent to the accounting system: signed so that it can be checked, tried again on the
//! schedule, set aside after the last try, sent again by a person, and never sent twice for one try.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use laravel::http::client::{self, HttpFake, Request};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::domains::integrations::application::ports::{Call, Ports, Receiver};
use crate::domains::integrations::{
    Delivery, DeliveryStatus, Draft, IntegrationRefusal, SignedHttp, Silence, Target, deliver_events, ports,
    ports_with, signature,
};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::{Person, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

pub const SECRET: &str = "rahasia-penandatangan-akuntansi-01";
pub const RECEIVER: &str = "https://akuntansi.example.test/hrms/events";
const KEY: &str = "6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11:2026-12:v1";

pub fn draft(key: &str) -> Draft {
    Draft {
        event_name: "hrms.payroll.cutoff_exported.v1".to_owned(),
        idempotency_key: key.to_owned(),
        subject: "payroll:2026-12".to_owned(),
        payload: json!({ "period": "2026-12", "total": 16_250_000 }),
    }
}

/// Monday 14 December 2026, a company with a person who manages the integrations, and an endpoint.
pub async fn office(app: &Application, active: bool) -> Person {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    let platform = platform();
    let _web = platform.serve();
    let person = Person::with(
        app,
        &platform,
        "sub-sari",
        &[permission::INTEGRATIONS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    person
        .put(
            app,
            "/integrations/accounting",
            json!({ "url": RECEIVER, "signing_secret": SECRET, "active": active }),
        )
        .await
        .assert_redirect_back_without_errors();

    person
}

pub async fn enqueue(key: &str) -> bool {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        deliver_events::enqueue(&ports(), &tenant, &draft(key)).await.unwrap()
    })
    .await
}

/// Runs the scheduler's work once, `minutes` later than the last time.
pub async fn run_after(app: &Application, minutes: i64) -> deliver_events::Delivered {
    app.travel(minutes.minutes());
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        deliver_events::deliver_due(&ports(), &tenant).await.unwrap()
    })
    .await
}

pub async fn delivery(key: &str) -> Delivery {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        deliver_events::delivery_of(&ports(), TenantScope::of(&tenant), key)
            .await
            .unwrap()
            .expect("a delivery")
    })
    .await
}

/// The receiver, answering as told and keeping what it was sent.
pub fn receiver(answers: client::Sequence) -> HttpFake {
    client::fake().with("akuntansi.example.test/*", answers)
}

fn ok() -> client::FakeResponse {
    client::response().status(200).json(json!({ "received": true }))
}

fn down() -> client::FakeResponse {
    client::response()
        .status(500)
        .body("rahasia-dari-penerima: stack trace")
}

fn sent(fake: &HttpFake) -> Vec<Request> {
    fake.sent()
}

#[laravel::test(app = create)]
async fn a_delivery_carries_a_signature_the_receiver_can_check(app: Application) {
    office(&app, true).await;
    let fake = receiver(client::sequence().push(ok()));

    assert!(enqueue(KEY).await);
    assert_eq!(run_after(&app, 0).await.accepted, 1);

    let requests = sent(&fake);
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.url(), RECEIVER);
    assert_eq!(request.header("idempotency-key"), Some(KEY));
    assert_eq!(request.header("x-hrms-event"), Some("hrms.payroll.cutoff_exported.v1"));
    let timestamp = request.header("x-hrms-timestamp").expect("a timestamp");
    let given = request.header("x-hrms-signature").expect("a signature");
    assert!(given.starts_with("sha256="));
    assert_eq!(given, signature(SECRET, timestamp, request.body()));
    // What was changed on the way, or signed with another secret, does not verify.
    let mut changed = request.body().to_vec();
    changed.push(b' ');
    assert_ne!(given, signature(SECRET, timestamp, &changed));
    assert_ne!(
        given,
        signature("rahasia-yang-lain-sekali-lagi-ya", timestamp, request.body())
    );
    let body: Value = serde_json::from_slice(request.body()).unwrap();
    assert_eq!(body["name"], "hrms.payroll.cutoff_exported.v1");
    assert_eq!(body["payload"]["total"], 16_250_000);
    assert_eq!(delivery(KEY).await.status, DeliveryStatus::Accepted);
}

#[laravel::test(app = create)]
async fn nothing_is_made_without_an_active_endpoint_and_a_key_makes_one_delivery(app: Application) {
    let person = office(&app, false).await;
    assert!(!enqueue(KEY).await);

    person
        .put(
            &app,
            "/integrations/accounting",
            json!({ "url": RECEIVER, "active": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    let fake = receiver(client::sequence().push(ok()));
    assert!(enqueue(KEY).await);
    assert!(!enqueue(KEY).await);
    assert_eq!(run_after(&app, 0).await.accepted, 1);
    assert_eq!(sent(&fake).len(), 1);
}

#[laravel::test(app = create)]
async fn a_second_run_does_not_send_a_try_again(app: Application) {
    office(&app, true).await;
    let fake = receiver(client::sequence().push(ok()).when_empty(ok()));
    enqueue(KEY).await;

    let (first, second) = (run_after(&app, 0).await, run_after(&app, 0).await);
    assert_eq!((first.accepted, second.accepted), (1, 0));
    assert_eq!(sent(&fake).len(), 1);
    // Nothing more is sent for what the receiver took, however much later.
    run_after(&app, 600).await;
    assert_eq!(sent(&fake).len(), 1);
}

#[laravel::test(app = create)]
async fn failures_are_tried_again_after_1_5_30_120_and_720_minutes_and_then_set_aside(app: Application) {
    office(&app, true).await;
    let fake = receiver(client::sequence().when_empty(down()));
    enqueue(KEY).await;

    run_after(&app, 0).await;
    let first = delivery(KEY).await;
    assert_eq!((first.status, first.attempts), (DeliveryStatus::Pending, 1));
    // Not yet: a run a little before the wait is over sends nothing.
    run_after(&app, 0).await;
    assert_eq!(sent(&fake).len(), 1);

    let mut waited = 0;
    for (wait, attempts) in [(1, 2), (5, 3), (30, 4), (120, 5), (720, 6)] {
        run_after(&app, wait - 1).await;
        assert_eq!(sent(&fake).len(), attempts - 1, "{wait} minutes: not yet");
        run_after(&app, 1).await;
        assert_eq!(sent(&fake).len(), attempts, "{wait} minutes: sent");
        waited += wait;
    }
    assert_eq!(waited, 876);
    let last = delivery(KEY).await;
    assert_eq!((last.status, last.attempts), (DeliveryStatus::Failed, 6));
    assert_eq!(last.last_status, Some(500));
    // What the person sees says what happened, not what the receiver said or where it lives.
    let error = last.last_error.unwrap();
    assert!(
        !error.contains("rahasia-dari-penerima") && !error.contains("akuntansi.example.test"),
        "{error}"
    );

    // Set aside: no seventh try, however long it waits.
    run_after(&app, 5000).await;
    assert_eq!(sent(&fake).len(), 6);
}

#[laravel::test(app = create)]
async fn a_delivery_that_fails_once_is_accepted_the_next_time_under_the_same_key(app: Application) {
    office(&app, true).await;
    let fake = receiver(client::sequence().push(down()).push(ok()));
    enqueue(KEY).await;

    assert_eq!(run_after(&app, 0).await.retrying, 1);
    assert_eq!(run_after(&app, 1).await.accepted, 1);
    let requests = sent(&fake);
    assert_eq!(requests[0].body(), requests[1].body());
    assert_eq!(
        requests[0].header("idempotency-key"),
        requests[1].header("idempotency-key")
    );
    assert_eq!(delivery(KEY).await.status, DeliveryStatus::Accepted);
}

#[laravel::test(app = create)]
async fn a_receiver_that_cannot_be_reached_is_tried_again(app: Application) {
    office(&app, true).await;
    let _fake = client::fake().with("akuntansi.example.test/*", client::failed_connection());
    enqueue(KEY).await;

    run_after(&app, 0).await;
    let tried = delivery(KEY).await;
    assert_eq!((tried.status, tried.last_status), (DeliveryStatus::Pending, None));
    assert!(tried.last_error.is_some());
}

#[laravel::test(app = create)]
async fn a_failed_delivery_is_sent_again_by_a_person_with_the_body_and_key_it_had(app: Application) {
    office(&app, true).await;
    let fake = receiver(client::sequence().when_empty(down()));
    enqueue(KEY).await;
    run_after(&app, 0).await;
    for wait in [1, 5, 30, 120, 720] {
        run_after(&app, wait).await;
    }
    let failed = delivery(KEY).await;
    assert_eq!(failed.status, DeliveryStatus::Failed);

    // The receiver is back.
    let fake_again = receiver(client::sequence().push(ok()));
    let resent = in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let actor = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        let waiting = deliver_events::resend(&ports(), &tenant, &actor, 9999).await.unwrap();
        assert!(matches!(waiting, Err(IntegrationRefusal::UnknownDelivery)));
        deliver_events::resend(&ports(), &tenant, &actor, failed.id)
            .await
            .unwrap()
    })
    .await;
    assert!(resent.is_ok());
    let again = delivery(KEY).await;
    assert_eq!(
        (again.status, again.attempts, again.resends),
        (DeliveryStatus::Pending, 0, 1)
    );
    assert_eq!(run_after(&app, 0).await.accepted, 1);
    let requests = sent(&fake_again);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].body(), failed.body.as_bytes());
    assert_eq!(requests[0].header("idempotency-key"), Some(KEY));
    assert_eq!(sent(&fake).len(), 6);

    // One that was taken is not sent again by asking.
    let refused = in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let actor = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        deliver_events::resend(&ports(), &tenant, &actor, failed.id)
            .await
            .unwrap()
    })
    .await;
    assert!(matches!(refused, Err(IntegrationRefusal::NotFailed)));
}

#[laravel::test(app = create)]
async fn a_delivery_called_off_is_not_sent(app: Application) {
    office(&app, true).await;
    let fake = receiver(client::sequence().when_empty(ok()));
    enqueue(KEY).await;
    let called_off = in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        deliver_events::cancel(&ports(), TenantScope::of(&tenant), KEY)
            .await
            .unwrap()
    })
    .await;
    assert!(called_off);

    run_after(&app, 10).await;
    assert!(sent(&fake).is_empty());
    assert_eq!(delivery(KEY).await.status, DeliveryStatus::Cancelled);
}

/// A server on the loopback that answers each connection with `answer` and counts the connections.
pub fn serve(answer: String) -> (u16, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (counted, kept) = (hits.clone(), heard.clone());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            let mut buffer = [0u8; 8192];
            let read = stream.read(&mut buffer).unwrap_or(0);
            kept.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buffer[..read]).into_owned());
            counted.fetch_add(1, Ordering::SeqCst);
            stream.write_all(answer.as_bytes()).ok();
        }
    });

    (port, hits, heard)
}

fn call<'a>(body: &'a str, signed: &'a str) -> Call<'a> {
    Call {
        event: "hrms.payroll.cutoff_exported.v1",
        key: KEY,
        body,
        timestamp: "1765800000",
        signature: signed,
        correlation_id: None,
    }
}

#[laravel::test(app = create)]
async fn a_redirect_is_not_followed_so_the_signed_body_goes_nowhere_else(app: Application) {
    drop(app);
    let (elsewhere, elsewhere_hits, _) =
        serve("HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_owned());
    let (port, hits, heard) = serve(format!(
        "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:{elsewhere}/ambil\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    ));
    let target = Target {
        url: format!("http://127.0.0.1:{port}/hook"),
        secret: SECRET.to_owned(),
    };

    let outcome = ports_with(false)
        .receiver()
        .send(&target, &call("{}", "sha256=x"))
        .await;

    assert_eq!(outcome.status(), Some(302));
    assert!(!outcome.is_accepted());
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(elsewhere_hits.load(Ordering::SeqCst), 0);
    let request = heard.lock().unwrap()[0].to_lowercase();
    assert!(request.starts_with("post /hook"), "{request}");
    assert!(request.contains("idempotency-key: ") && request.contains("x-hrms-signature: sha256=x"));
}

#[laravel::test(app = create)]
async fn in_production_a_name_that_leads_into_the_platforms_network_is_not_called(app: Application) {
    drop(app);
    let (port, hits, _) = serve("HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_owned());
    for url in [
        format!("http://127.0.0.1:{port}/hook"),
        format!("http://localhost:{port}/hook"),
        "http://169.254.169.254/latest/meta-data".to_owned(),
        "http://[::1]/hook".to_owned(),
        "http://10.0.0.5/hook".to_owned(),
    ] {
        let target = Target {
            url: url.clone(),
            secret: SECRET.to_owned(),
        };
        let outcome = ports_with(true).receiver().send(&target, &call("{}", "sha256=x")).await;
        assert_eq!(outcome.status(), None, "{url}");
        assert!(!outcome.is_accepted(), "{url}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

/// A run that has been sending for a while still holds and signs each try from the moment it makes
/// it, not from when the run began.
#[laravel::test(app = create)]
async fn each_try_is_timed_and_signed_at_the_moment_it_is_made(app: Application) {
    office(&app, true).await;
    assert!(enqueue("k-1").await);
    assert!(enqueue("k-2").await);
    let clock = app.clone();
    let fake = client::fake().with("akuntansi.example.test/*", move |_: &Request| {
        // Every try takes ten minutes, longer than a try is held for.
        clock.travel(10.minutes());
        ok()
    });

    assert_eq!(run_after(&app, 0).await.accepted, 2);

    let signed: Vec<i64> = sent(&fake)
        .iter()
        .map(|request| request.header("x-hrms-timestamp").unwrap().parse().unwrap())
        .collect();
    assert_eq!(signed[1] - signed[0], 600, "{signed:?}");
}

/// A tenant's own endpoint may answer with anything, of any size. Only the start is read.
#[laravel::test(app = create)]
async fn an_endless_answer_is_read_no_further_than_what_is_kept(app: Application) {
    drop(app);
    const OFFERED: usize = 64 * 1024 * 1024;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let receiver_side = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
        stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
        let mut buffer = [0u8; 8192];
        assert!(stream.read(&mut buffer).is_ok_and(|read| read > 0), "no call came");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n")
            .unwrap();
        let chunk = [b'a'; 64 * 1024];
        let mut written = 0;
        while written < OFFERED && stream.write_all(&chunk).is_ok() {
            written += chunk.len();
        }

        written
    });
    let target = Target {
        url: format!("http://127.0.0.1:{port}/hook"),
        secret: SECRET.to_owned(),
    };

    let answer = SignedHttp { strict: false }
        .deliver(&target.url, &call("{}", "sha256=00"))
        .await
        .expect("an answer");

    assert_eq!((answer.status, answer.body.len()), (200, 256 * 1024));
    let written = receiver_side.join().unwrap();
    assert!(written < OFFERED / 2, "{written} bytes were taken off the wire");
}

/// The ten seconds cover the whole answer, not only the wait for it to begin.
#[laravel::test(app = create)]
async fn an_answer_that_trickles_is_given_up_on_in_time(app: Application) {
    drop(app);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
        let mut buffer = [0u8; 8192];
        assert!(stream.read(&mut buffer).is_ok_and(|read| read > 0), "no call came");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n")
            .unwrap();
        for _ in 0..25 {
            if stream.write_all(b"a").is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });

    let started = std::time::Instant::now();
    let answer = SignedHttp { strict: false }
        .deliver(&format!("http://127.0.0.1:{port}/hook"), &call("{}", "sha256=00"))
        .await;

    assert!(matches!(answer, Err(Silence::TimedOut)), "answered");
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
}
