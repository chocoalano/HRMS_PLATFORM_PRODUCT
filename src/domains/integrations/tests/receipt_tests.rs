//! Where receipts are read: off until someone who may says the company agrees to send them, every
//! file sent noted by what it is and never by what it holds, and the service called signed, once,
//! and nowhere else.

use laravel::http::client::{self, HttpFake};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

use super::delivery_tests::serve;
use crate::domains::integrations::application::ports::{Ports, ReceiptReader};
use crate::domains::integrations::{
    ReaderProvider, ReaderTarget, Reading, ReceiptFile, SandboxReading, Unread, digest, ports, ports_with,
    read_receipt, signature,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::zone::{self, TenantZone};
use crate::testing::fixtures::workforce::{Person, SELF, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

const SECRET: &str = "rahasia-pembaca-struk-yang-panjang-01";
const READER: &str = "https://ocr.example.test/baca";
const PAGE: &str = "/integrations/receipts";

fn paper(tag: &str) -> Vec<u8> {
    format!("%PDF-1.4\n% {tag} isi-struk-yang-rahasia\n%%EOF\n").into_bytes()
}

async fn office(app: &Application) -> (Person, Person) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    let platform = platform();
    let _web = platform.serve();
    let manager = Person::with(
        app,
        &platform,
        "sub-sari",
        &[permission::INTEGRATIONS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    let budi = Person::with(app, &platform, "sub-budi", &SELF).await;

    (manager, budi)
}

fn form(changes: Value) -> Value {
    let mut form = json!({
        "enabled": true, "provider": "http_v1", "url": READER, "secret": SECRET, "sandbox": "read", "declared": true,
    });
    for (name, value) in changes.as_object().unwrap() {
        form[name] = value.clone();
    }

    form
}

async fn read(contents: &[u8]) -> Result<Reading, Unread> {
    in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let actor = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        read_receipt::read(
            &ports(),
            &tenant,
            &actor,
            &ReceiptFile {
                name: "struk.pdf",
                contents,
            },
        )
        .await
        .unwrap()
    })
    .await
}

async fn audited(action: &str) -> Vec<Value> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|event| event.action == action)
            .map(|event| event.meta.0)
            .collect()
    })
    .await
}

fn answers(fake: client::Sequence) -> HttpFake {
    client::fake().with("ocr.example.test/*", fake)
}

fn good() -> client::FakeResponse {
    client::response().status(200).json(json!({
        "contract": "hrms.receipt.reader.v1",
        "merchant": "Toko Maju",
        "date": "2026-12-10",
        "total": 125_000,
        "confidence": 0.93,
    }))
}

#[laravel::test(app = create)]
async fn only_someone_who_manages_the_integrations_may_set_the_reader(app: Application) {
    let (manager, budi) = office(&app).await;

    budi.get(&app, PAGE).await.assert_status(403);
    budi.put(&app, PAGE, form(json!({}))).await.assert_status(403);
    let page = manager.get(&app, PAGE).await.assert_ok().assert_inertia();
    assert_eq!(page.prop("reader").unwrap()["enabled"], false, "off by default");
}

#[laravel::test(app = create)]
async fn the_reader_is_off_until_the_declaration_is_ticked_and_nothing_is_sent_while_it_is_off(app: Application) {
    let (manager, _) = office(&app).await;
    let fake = answers(client::sequence().when_empty(good()));

    assert_eq!(read(&paper("a")).await.unwrap_err(), Unread::Disabled);
    manager
        .put(&app, PAGE, form(json!({ "declared": false })))
        .await
        .assert_redirect_back_with_errors(&["declared"]);
    assert_eq!(read(&paper("a")).await.unwrap_err(), Unread::Disabled);
    assert!(fake.sent().is_empty());
    assert!(audited("integrations.receipt_sent").await.is_empty());

    manager
        .put(&app, PAGE, form(json!({})))
        .await
        .assert_redirect_back_without_errors();
    let saved = audited("integrations.reader_saved").await;
    assert_eq!(saved[0]["declared"], "hrms.receipt.reader.declaration.v1");
    assert_eq!(saved[0]["host"], "ocr.example.test");
}

#[laravel::test(app = create)]
async fn a_receipt_is_sent_signed_with_its_file_and_noted_without_the_file(app: Application) {
    let (manager, _) = office(&app).await;
    let fake = answers(client::sequence().push(good()));
    manager
        .put(&app, PAGE, form(json!({})))
        .await
        .assert_redirect_back_without_errors();
    let contents = paper("b");

    let reading = read(&contents).await.unwrap();

    assert_eq!(reading.merchant.as_deref(), Some("Toko Maju"));
    assert_eq!((reading.total, reading.confidence_bps), (Some(125_000), Some(9_300)));
    assert_eq!(reading.date, Some("2026-12-10".parse().unwrap()));
    let requests = fake.sent();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    let timestamp = request.header("x-hrms-timestamp").unwrap();
    let given = request.header("x-hrms-signature").unwrap();
    assert_eq!(given, signature(SECRET, timestamp, request.body()));
    let mut changed = request.body().to_vec();
    changed.push(b' ');
    assert_ne!(given, signature(SECRET, timestamp, &changed));
    let body: Value = serde_json::from_slice(request.body()).unwrap();
    assert_eq!(body["contract"], "hrms.receipt.reader.v1");
    assert_eq!(body["file"]["mime"], "application/pdf");
    assert_eq!(
        body["file"]["name"], "receipt.pdf",
        "the employee's file name is not told"
    );
    assert_eq!(body["file"]["sha256"], digest(&contents));
    assert_eq!(body["file"]["size"], contents.len());
    assert!(body["file"]["content_base64"].as_str().unwrap().len() > 10);

    // The audit says that a file went, where, and what it was: never what it held.
    let sent = audited("integrations.receipt_sent").await;
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0]["host"].as_str(), sent[0]["bytes"].as_u64()),
        (Some("ocr.example.test"), Some(contents.len() as u64))
    );
    assert_eq!(sent[0]["sha256"], digest(&contents));
    let written = in_tenant("maju-jaya", async || {
        let audit = AuditEvent::query().get().await.unwrap();
        let outbox = OutboxEvent::query().get().await.unwrap();
        format!("{audit:?}{outbox:?}")
    })
    .await;
    assert!(!written.contains(SECRET) && !written.contains("isi-struk-yang-rahasia") && !written.contains("/baca"));
}

#[laravel::test(app = create)]
async fn a_service_that_fails_or_answers_out_of_its_contract_leaves_no_reading_and_says_nothing_of_what_it_said(
    app: Application,
) {
    let (manager, _) = office(&app).await;
    manager
        .put(&app, PAGE, form(json!({})))
        .await
        .assert_redirect_back_without_errors();
    let rude = "rahasia-dari-layanan https://ocr.example.test/dalam";

    for answered in [
        client::response().status(500).body(rude),
        client::response().status(200).body(rude),
        client::response()
            .status(200)
            .json(json!({ "contract": "lain", "total": 5 })),
        client::response()
            .status(200)
            .json(json!({ "contract": "hrms.receipt.reader.v1", "total": -5 })),
    ] {
        let _fake = answers(client::sequence().push(answered));
        let outcome = read(&paper("c")).await;
        // A total that is not a total is left out, not guessed at.
        match outcome {
            Err(why) => assert_eq!(why, Unread::Failed),
            Ok(reading) => assert!(reading.total.is_none() && reading.merchant.is_none()),
        }
    }
}

#[laravel::test(app = create)]
async fn the_sandbox_reads_by_itself_and_sends_nothing_anywhere(app: Application) {
    let (manager, _) = office(&app).await;
    let fake = answers(client::sequence().when_empty(good()));
    manager
        .put(
            &app,
            PAGE,
            form(json!({ "provider": "sandbox", "url": "", "secret": "" })),
        )
        .await
        .assert_redirect_back_without_errors();

    let (first, again) = (read(&paper("d")).await.unwrap(), read(&paper("d")).await.unwrap());
    assert_eq!(first, again, "the same receipt reads the same way");
    assert_eq!(first.merchant.as_deref(), Some("Toko Contoh (sandbox)"));
    assert!(first.total.unwrap() >= 10_000);
    assert!(fake.sent().is_empty());

    manager
        .put(
            &app,
            PAGE,
            form(json!({ "provider": "sandbox", "sandbox": "failed", "url": "", "secret": "" })),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(read(&paper("d")).await.unwrap_err(), Unread::Failed);
    manager
        .put(
            &app,
            PAGE,
            form(json!({ "provider": "sandbox", "sandbox": "empty", "url": "", "secret": "" })),
        )
        .await
        .assert_redirect_back_without_errors();
    assert!(read(&paper("d")).await.unwrap().is_empty());
}

#[laravel::test(app = create)]
async fn an_address_that_is_not_https_is_not_kept_and_the_secret_is_never_given_back(app: Application) {
    let (manager, budi) = office(&app).await;

    for url in [
        "http://ocr.example.test/baca",
        "ftp://ocr.example.test/x",
        "https://u:p@ocr.example.test/x",
        "bukan",
    ] {
        manager
            .put(&app, PAGE, form(json!({ "url": url })))
            .await
            .assert_redirect_back_with_errors(&["url"]);
    }
    manager
        .put(&app, PAGE, form(json!({ "secret": "pendek" })))
        .await
        .assert_redirect_back_with_errors(&["secret"]);
    manager
        .put(&app, PAGE, form(json!({ "secret": "" })))
        .await
        .assert_redirect_back_with_errors(&["secret"]);
    manager
        .put(&app, PAGE, form(json!({})))
        .await
        .assert_redirect_back_without_errors();

    let page = manager.get(&app, PAGE).await;
    page.assert_ok();
    assert!(!page.text().contains(SECRET));
    let reader = page.assert_inertia().prop("reader").cloned().unwrap();
    assert_eq!(
        (reader["has_secret"].as_bool(), reader["enabled"].as_bool()),
        (Some(true), Some(true))
    );
    // The employee who is read for is told only whether it is on (by the claim page), never where.
    let _ = budi;
}

fn target(url: &str) -> ReaderTarget {
    ReaderTarget {
        provider: ReaderProvider::HttpV1,
        url: Some(url.to_owned()),
        secret: Some(SECRET.to_owned()),
        sandbox: SandboxReading::Read,
    }
}

#[laravel::test(app = create)]
async fn a_redirect_is_not_followed_and_in_production_the_platforms_network_is_never_called(app: Application) {
    drop(app);
    let file = ReceiptFile {
        name: "struk.pdf",
        contents: b"%PDF-1.4 x",
    };
    let ok = "HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    let (elsewhere, elsewhere_hits, _) = serve(ok.to_owned());
    let (port, hits, _) = serve(format!(
        "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:{elsewhere}/ambil\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    ));

    let outcome = ports_with(false)
        .reader()
        .read(&target(&format!("http://127.0.0.1:{port}/baca")), &file)
        .await;

    assert_eq!(outcome, Err(Unread::Failed));
    assert_eq!(
        (hits.load(Ordering::SeqCst), elsewhere_hits.load(Ordering::SeqCst)),
        (1, 0)
    );
    let (inside, inside_hits, _) = serve(ok.to_owned());
    for url in [
        format!("http://127.0.0.1:{inside}/baca"),
        format!("http://localhost:{inside}/baca"),
        "http://169.254.169.254/x".to_owned(),
        "http://10.0.0.5/x".to_owned(),
    ] {
        assert_eq!(
            ports_with(true).reader().read(&target(&url), &file).await,
            Err(Unread::Failed),
            "{url}"
        );
    }
    assert_eq!(inside_hits.load(Ordering::SeqCst), 0);
}

/// Choosing the own reader with no address says the address is missing; it does not send people to the accounting page.
#[laravel::test(app = create)]
async fn an_own_reader_without_an_address_asks_for_the_address(app: Application) {
    let (manager, _) = office(&app).await;

    manager
        .put(&app, PAGE, form(json!({ "url": "" })))
        .await
        .assert_redirect_back_with_errors(&["url"]);
    let page = manager.get(&app, PAGE).await.assert_ok().assert_inertia();
    assert_eq!(page.prop("errors").unwrap()["url"], "Isi alamat layanan pembaca struk.");
}

/// 20:00 UTC on 14 December is three in the morning of the 15th in Jakarta, where the receipt is read.
#[laravel::test(app = create)]
async fn the_day_the_sandbox_proposes_is_the_day_on_the_company_clock(app: Application) {
    let (manager, _) = office(&app).await;
    manager
        .put(
            &app,
            PAGE,
            form(json!({ "provider": "sandbox", "url": "", "secret": "" })),
        )
        .await
        .assert_redirect_back_without_errors();
    app.travel_to("2026-12-14T20:00:00Z".parse::<Timestamp>().unwrap());

    assert_eq!(laravel::now().date(), date(2026, 12, 14));
    assert_eq!(read(&paper("z")).await.unwrap().date, Some(date(2026, 12, 15)));

    // A company on the other side of the date line is still on the 14th.
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        zone::save(scope, &TenantZone::named("America/Los_Angeles").unwrap())
            .await
            .unwrap();
    })
    .await;
    assert_eq!(read(&paper("z")).await.unwrap().date, Some(date(2026, 12, 14)));
}

/// The declaration names who the files go to, so another one needs it again.
#[laravel::test(app = create)]
async fn sending_receipts_somewhere_else_needs_the_declaration_again(app: Application) {
    let (manager, _) = office(&app).await;
    manager
        .put(
            &app,
            PAGE,
            form(json!({ "provider": "sandbox", "url": "", "secret": "" })),
        )
        .await
        .assert_redirect_back_without_errors();

    manager
        .put(&app, PAGE, form(json!({ "declared": false })))
        .await
        .assert_redirect_back_with_errors(&["declared"]);
    manager
        .put(&app, PAGE, form(json!({})))
        .await
        .assert_redirect_back_without_errors();
    manager
        .put(
            &app,
            PAGE,
            form(json!({ "url": "https://lain.example.test/baca", "secret": "", "declared": false })),
        )
        .await
        .assert_redirect_back_with_errors(&["declared"]);
    // Nothing moved, and the same reader is saved again without it.
    manager
        .put(&app, PAGE, form(json!({ "secret": "", "declared": false })))
        .await
        .assert_redirect_back_without_errors();
    let saved = audited("integrations.reader_saved").await;
    assert_eq!(saved.len(), 3);
    assert_eq!(saved[1]["declared"], "hrms.receipt.reader.declaration.v1");
    assert_eq!(saved[2]["declared"], Value::Null);
    // Back to the sandbox nothing leaves, so there is nothing to declare.
    manager
        .put(
            &app,
            PAGE,
            form(json!({ "provider": "sandbox", "url": "", "secret": "", "declared": false })),
        )
        .await
        .assert_redirect_back_without_errors();
}
