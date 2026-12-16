//! Reading a receipt for the claim form: a proposal and nothing more. Off until the company says
//! so, never in the way of the claim, kept for the person it was read for, and set beside the claim
//! for the approver, with a warning when its total is not what was claimed.

use laravel::http::client::{self, Attachment, HttpFake};
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::reimbursement::gap_exceeds;
use crate::domains::reimbursement::read_receipt::digest;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to};
use crate::testing::fixtures::{create, in_tenant, platform};

const READER: &str = "https://ocr.example.test/baca";
const SECRET: &str = "rahasia-pembaca-struk-yang-panjang-01";
const READINGS: &str = "/reimbursements/receipt-readings";
const CLAIMS: &str = "/reimbursements/claims";

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
    andi_id: u64,
}

/// Monday 14 December 2026. Budi reports to Andi; Sari manages reimbursement and the integrations.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(
        app,
        platform,
        "sub-sari",
        &[
            permission::REIMBURSEMENT_MANAGE,
            permission::INTEGRATIONS_MANAGE,
            permission::EMPLOYEES_UPDATE,
            permission::SELF_VIEW,
        ],
    )
    .await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    hr.post(
        app,
        "/reimbursements/categories",
        json!({ "name": "Transport", "per_claim": 500_000, "per_month": 5_000_000, "needs_receipt": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    Office {
        hr,
        budi,
        andi,
        andi_id,
    }
}

async fn category(app: &Application, office: &Office) -> u64 {
    let categories = office.hr.list(app, "/reimbursements", "categories").await;

    categories
        .last()
        .and_then(|one| one["id"].as_u64())
        .expect("a category")
}

fn bytes(tag: &str) -> Vec<u8> {
    format!("%PDF-1.4\n% {tag}\n%%EOF\n").into_bytes()
}

fn paper(tag: &str) -> Attachment {
    Attachment::from_data(bytes(tag), "struk.pdf")
}

async fn reader_on(app: &Application, office: &Office) {
    office
        .hr
        .put(
            app,
            "/integrations/receipts",
            json!({ "enabled": true, "provider": "http_v1", "url": READER, "secret": SECRET, "declared": true }),
        )
        .await
        .assert_redirect_back_without_errors();
}

fn reader(answers: client::Sequence) -> HttpFake {
    client::fake().with("ocr.example.test/*", answers)
}

fn total(total: i64) -> client::FakeResponse {
    client::response().status(200).json(json!({
        "contract": "hrms.receipt.reader.v1",
        "merchant": "Toko Maju",
        "date": "2026-12-10",
        "total": total,
        "confidence": 0.9,
    }))
}

/// What the form is told after a receipt is read.
async fn reading(app: &Application, who: &Person, tag: &str) -> Value {
    who.upload(app, READINGS, json!({}), "receipt", paper(tag))
        .follow_redirects()
        .await
        .assert_ok()
        .assert_inertia()
        .page()
        .flash["receipt_reading"]
        .clone()
}

async fn claim(app: &Application, who: &Person, category: u64, amount: i64, tag: &str) {
    on(app, who, category, amount, tag, "2026-12-10").await;
}

async fn on(app: &Application, who: &Person, category: u64, amount: i64, tag: &str, day: &str) {
    who.upload(
        app,
        CLAIMS,
        json!({ "category_id": category, "amount": amount, "expense_date": day, "description": "Taksi ke klien" }),
        "receipt",
        paper(tag),
    )
    .await
    .assert_redirect_back_without_errors();
}

/// Andi's inbox, the checks of the claim that waits, and the claim answered so that the next one is
/// the only one waiting.
async fn checks_and_answer(app: &Application, andi: &Person) -> Vec<Value> {
    let waiting = andi.list(app, "/approvals", "waiting").await;
    assert_eq!(waiting.len(), 1);
    let checks = waiting[0]["checks"].as_array().cloned().unwrap_or_default();
    andi.put(
        app,
        waiting[0]["decide_url"].as_str().unwrap(),
        json!({ "approved": true, "level": 1 }),
    )
    .await
    .assert_redirect_back_without_errors();

    checks
}

fn check<'a>(checks: &'a [Value], label: &str) -> Option<&'a Value> {
    checks.iter().find(|one| one["label"] == label)
}

#[test]
fn a_total_more_than_one_percent_from_the_amount_claimed_is_a_gap() {
    for (read, claimed, gap) in [
        (100_000, 100_000, false),
        (101_000, 100_000, false),
        (99_000, 100_000, false),
        (101_001, 100_000, true),
        (98_999, 100_000, true),
        (250_000, 100_000, true),
        (1, 1, false),
        (1, 2, true),
    ] {
        assert_eq!(gap_exceeds(read, claimed), gap, "read {read}, claimed {claimed}");
    }
}

#[laravel::test(app = create)]
async fn with_the_reader_off_nothing_is_read_or_sent_and_the_claim_goes_on_as_it_did(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office).await;
    let fake = reader(client::sequence().when_empty(total(100_000)));

    assert_eq!(reading(&app, &office.budi, "a").await["status"], "disabled");
    claim(&app, &office.budi, transport, 100_000, "a").await;

    assert!(fake.sent().is_empty());
    let checks = checks_and_answer(&app, &office.andi).await;
    assert!(check(&checks, "Struk").is_some());
    assert!(check(&checks, "Hasil baca struk (usulan mesin)").is_none());
    assert!(check(&checks, "Total struk dan klaim").is_none());
}

#[laravel::test(app = create)]
async fn a_reading_is_a_proposal_for_the_form_and_a_failing_reader_does_not_stop_the_claim(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office).await;
    reader_on(&app, &office).await;
    let _fake = reader(
        client::sequence()
            .push(total(125_000))
            .push(client::response().status(500).body("rahasia-dari-layanan"))
            .push(
                client::response()
                    .status(200)
                    .json(json!({ "contract": "hrms.receipt.reader.v1" })),
            ),
    );

    let read = reading(&app, &office.budi, "b").await;
    assert_eq!(read["status"], "read");
    assert_eq!(
        (read["merchant"].as_str(), read["total"].as_i64(), read["date"].as_str()),
        (Some("Toko Maju"), Some(125_000), Some("2026-12-10"))
    );
    assert_eq!(read["confidence"].as_f64(), Some(0.9));
    // The audit says that a reading was kept and for which file, and not what it said.
    let kept = in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|event| event.action == "reimbursement.receipt_read")
            .map(|event| format!("{:?} {:?}", event.subject, event.meta.0))
            .collect::<Vec<_>>()
    })
    .await;
    assert_eq!(kept.len(), 1);
    assert!(kept[0].contains(&digest(&bytes("b"))));
    assert!(!kept[0].contains("Toko Maju") && !kept[0].contains("125000"));

    let failed = reading(&app, &office.budi, "c").await;
    assert_eq!(failed, json!({ "status": "failed" }));
    assert!(!failed.to_string().contains("rahasia"));
    assert_eq!(reading(&app, &office.budi, "d").await, json!({ "status": "nothing" }));
    // The claim does not depend on any of it.
    claim(&app, &office.budi, transport, 80_000, "c").await;
    let checks = checks_and_answer(&app, &office.andi).await;
    assert!(check(&checks, "Hasil baca struk (usulan mesin)").is_none());
}

#[laravel::test(app = create)]
async fn the_approver_sees_the_reading_and_a_warning_only_when_the_gap_is_over_one_percent(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office).await;
    reader_on(&app, &office).await;

    for (index, (read, claimed, warned)) in [
        (100_000, 100_000, false),
        (101_000, 100_000, false),
        (101_001, 100_000, true),
        (250_000, 100_000, true),
        (95_000, 100_000, true),
    ]
    .into_iter()
    .enumerate()
    {
        let _fake = reader(client::sequence().push(total(read)));
        let tag = format!("gap-{index}");
        assert_eq!(reading(&app, &office.budi, &tag).await["status"], "read");
        on(
            &app,
            &office.budi,
            transport,
            claimed,
            &tag,
            &format!("2026-12-{:02}", index + 1),
        )
        .await;

        let checks = checks_and_answer(&app, &office.andi).await;
        let summary = check(&checks, "Hasil baca struk (usulan mesin)").expect("what was read");
        assert_eq!(summary["ok"], true, "the reading itself is information");
        assert!(summary["value"].as_str().unwrap().contains("Toko Maju"));
        let gap = check(&checks, "Total struk dan klaim").expect("the comparison");
        assert_eq!(gap["ok"], !warned, "read {read}, claimed {claimed}");
    }
}

#[laravel::test(app = create)]
async fn a_reading_belongs_to_the_person_it_was_read_for_and_to_that_file_alone(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-eka", "Eka Putra");
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    let eka = Person::with(&app, &platform, "sub-eka", &SELF).await;
    let eka_id = employee("E-5", "Eka Putra", "2021-02-01", Some("sub-eka")).await;
    reports_to(eka_id, office.andi_id).await;
    let transport = category(&app, &office).await;
    reader_on(&app, &office).await;
    let _fake = reader(client::sequence().push(total(100_000)));
    assert_eq!(reading(&app, &office.budi, "mine").await["status"], "read");

    // Eka claims with the very same file: what was read for Budi is not shown for her.
    claim(&app, &eka, transport, 100_000, "mine").await;
    let checks = checks_and_answer(&app, &office.andi).await;
    assert!(check(&checks, "Hasil baca struk (usulan mesin)").is_none());
    // And Budi's claim with another file has none either.
    claim(&app, &office.budi, transport, 100_000, "other").await;
    let checks = checks_and_answer(&app, &office.andi).await;
    assert!(check(&checks, "Hasil baca struk (usulan mesin)").is_none());
    // What is kept is under the hash of the file, and only once for it.
    let kept = in_tenant("maju-jaya", async || {
        laravel::db::query!("SELECT sha256 FROM reimbursement_receipt_readings")
            .select()
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("sha256").unwrap())
            .collect::<Vec<_>>()
    })
    .await;
    assert_eq!(kept, vec![digest(&bytes("mine"))]);
}

#[laravel::test(app = create)]
async fn a_receipt_is_read_only_when_it_is_a_pdf_jpg_or_png_of_at_most_five_megabytes(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    reader_on(&app, &office).await;
    let fake = reader(client::sequence().when_empty(total(100_000)));
    let upload = async |body: Vec<u8>, name: &str| {
        office
            .budi
            .upload(&app, READINGS, json!({}), "receipt", Attachment::from_data(body, name))
            .await
    };

    upload(b"bukan struk".to_vec(), "struk.txt")
        .await
        .assert_redirect_back_with_errors(&["receipt"]);
    upload(vec![b'%'; 5 * 1024 * 1024 + 1], "besar.pdf")
        .await
        .assert_redirect_back_with_errors(&["receipt"]);
    upload(Vec::new(), "kosong.pdf")
        .await
        .assert_redirect_back_with_errors(&["receipt"]);
    assert!(fake.sent().is_empty(), "a file that is refused is not sent anywhere");
    upload(bytes("ok"), "struk.png")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(fake.sent().len(), 1);
}

#[laravel::test(app = create)]
async fn someone_who_is_nobody_in_the_company_cannot_have_a_receipt_read(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-tamu", "Tamu");
    let _web = platform.serve();
    let office = office(&app, &platform).await;
    reader_on(&app, &office).await;
    let tamu = Person::with(&app, &platform, "sub-tamu", &SELF).await;
    let fake = reader(client::sequence().when_empty(total(100_000)));

    tamu.upload(&app, READINGS, json!({}), "receipt", paper("x"))
        .await
        .assert_redirect_back_with_errors(&["receipt"]);
    assert!(fake.sent().is_empty());
}

/// A receipt sent from a phone, with the token of `sub`.
fn from_phone(app: &Application, sub: &str, name: &str, body: Vec<u8>) -> laravel::testing::TestRequest {
    app.post("/api/v1/hrms/reimbursements/receipt-readings")
        .token(crate::testing::fixtures::token_of(sub))
        .header("accept", "application/json")
        .attach("receipt", Attachment::from_data(body, name))
}

#[laravel::test(app = create)]
async fn a_phone_has_a_receipt_read_as_a_proposal_only_and_nothing_is_kept_on_a_claim(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;
    reader_on(&app, &office).await;
    drop(web);
    let api =
        crate::testing::fixtures::bearers().with("ocr.example.test/*", client::sequence().when_empty(total(125_000)));

    // Nobody without a token.
    app.post("/api/v1/hrms/reimbursements/receipt-readings")
        .header("accept", "application/json")
        .attach("receipt", paper("x"))
        .await
        .assert_status(401);

    let read = from_phone(&app, "sub-budi", "struk.pdf", bytes("a")).await;
    read.assert_ok();
    let read: Value = serde_json::from_str(&read.text()).unwrap();
    let proposal = &read["data"];
    assert_eq!(proposal["status"], "read");
    assert_eq!(proposal["proposal"], true);
    assert_eq!(
        (proposal["total"].as_i64(), proposal["merchant"].as_str()),
        (Some(125_000), Some("Toko Maju"))
    );
    assert_eq!(proposal["date"], "2026-12-10");
    assert!(proposal["confidence"].as_f64().unwrap() > 0.8);
    assert_eq!(
        api.sent()
            .iter()
            .filter(|call| call.url().contains("ocr.example.test"))
            .count(),
        1
    );

    // Wrong files are refused with the field, before anything is sent.
    let text = from_phone(&app, "sub-budi", "struk.txt", b"bukan struk".to_vec()).await;
    text.assert_status(422);
    assert!(text.text().contains("receipt"), "{}", text.text());
    assert_eq!(
        api.sent()
            .iter()
            .filter(|call| call.url().contains("ocr.example.test"))
            .count(),
        1
    );
}

#[laravel::test(app = create)]
async fn a_phone_is_told_when_the_reader_is_off_and_nothing_is_sent(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let _office = office(&app, &platform).await;
    drop(web);
    let api =
        crate::testing::fixtures::bearers().with("ocr.example.test/*", client::sequence().when_empty(total(125_000)));

    let off = from_phone(&app, "sub-budi", "struk.pdf", bytes("a")).await;
    off.assert_ok();
    let off: Value = serde_json::from_str(&off.text()).unwrap();
    assert_eq!(off["data"]["status"], "disabled");
    assert_eq!(off["data"]["proposal"], false);
    assert!(api.sent().iter().all(|call| !call.url().contains("ocr.example.test")));
}
