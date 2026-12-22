//! Reimbursement from asking to paid.

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::reimbursement::{Asking, Receipt, ReimbursementRefusal, ports, request_reimbursement};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::testing::fixtures::api::{body, get};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, reports_to, tenant};
use crate::testing::fixtures::{bearers, create, in_tenant, platform};

const HR: [&str; 3] = [
    permission::REIMBURSEMENT_MANAGE,
    permission::EMPLOYEES_UPDATE,
    permission::SELF_VIEW,
];

struct Office {
    hr: Person,
    budi: Person,
    andi: Person,
}

/// Monday 14 December 2026. Budi reports to Andi.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;

    Office { hr, budi, andi }
}

async fn category(app: &Application, office: &Office, body: Value) -> u64 {
    office
        .hr
        .post(app, "/reimbursements/categories", body)
        .await
        .assert_redirect_back_without_errors();
    office_name(&office.hr, app).await
}

async fn office_name(hr: &Person, app: &Application) -> u64 {
    let categories = hr.list(app, "/reimbursements", "categories").await;

    categories
        .last()
        .and_then(|one| one["id"].as_u64())
        .expect("a category")
}

fn transport() -> Value {
    json!({ "name": "Transport", "per_claim": 500_000, "per_month": 1_000_000, "needs_receipt": true })
}

fn claim(category: u64, day: &str, amount: i64) -> Value {
    json!({ "category_id": category, "amount": amount, "expense_date": day, "description": "Taksi ke klien" })
}

fn paper(tag: &str) -> Attachment {
    Attachment::from_data(format!("%PDF-1.4\n% {tag}\n%%EOF\n").into_bytes(), "struk.pdf")
}

async fn mine(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/reimbursements", "claims").await
}

/// The API has no route to answer this kind, so it must not be offered there: a client that took it
/// for another kind would answer whichever request of that kind shares the number.
#[laravel::test(app = create)]
async fn a_claim_waiting_is_not_offered_to_the_api(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let _api = bearers();
    let transport = category(&app, &office, transport()).await;

    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", 250_000),
            "receipt",
            paper("a"),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(office.andi.list(&app, "/approvals", "waiting").await.len(), 1);

    let offered = get(&app, "sub-andi", "/approvals").await;
    offered.assert_ok();
    assert_eq!(body(&offered)["data"], json!([]));
}

#[laravel::test(app = create)]
async fn a_claim_is_asked_agreed_to_and_paid_outside_payroll(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, transport()).await;

    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", 250_000),
            "receipt",
            paper("a"),
        )
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    assert_eq!(waiting[0]["subject"], "reimbursement");
    assert_eq!(waiting[0]["title"], "Transport Budi Santoso");
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    assert!(decide.starts_with("/reimbursements/request-decisions/"));
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();

    let line = mine(&app, &office.budi).await.remove(0);
    assert_eq!(
        (line["status"].as_str(), line["amount"].as_i64()),
        (Some("approved"), Some(250_000))
    );
    let id = line["id"].as_u64().unwrap();
    office
        .budi
        .post(
            &app,
            &format!("/reimbursements/payments/{id}"),
            json!({ "reference": "TRF-1" }),
        )
        .await
        .assert_status(403);
    office
        .hr
        .post(
            &app,
            &format!("/reimbursements/payments/{id}"),
            json!({ "reference": "TRF-1" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let paid = mine(&app, &office.budi).await.remove(0);
    assert_eq!(
        (paid["status"].as_str(), paid["paid_ref"].as_str()),
        (Some("paid"), Some("TRF-1"))
    );
    office
        .hr
        .post(
            &app,
            &format!("/reimbursements/payments/{id}"),
            json!({ "reference": "TRF-2" }),
        )
        .await
        .assert_redirect_back_with_errors(&["claim"]);
}

#[laravel::test(app = create)]
async fn a_receipt_is_read_only_by_those_concerned(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-eka", "Eka Putra");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let outsider = Person::with(&app, &platform, "sub-eka", &SELF).await;
    employee("E-5", "Eka Putra", "2021-02-01", Some("sub-eka")).await;
    let transport = category(&app, &office, transport()).await;
    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", 100_000),
            "receipt",
            paper("b"),
        )
        .await
        .assert_redirect_back_without_errors();

    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    let evidence = waiting[0]["evidence_url"].as_str().expect("a link").to_owned();
    office.andi.get(&app, &evidence).await.assert_ok();
    office.budi.get(&app, &evidence).await.assert_ok();
    office.hr.get(&app, &evidence).await.assert_ok();
    outsider.get(&app, &evidence).await.assert_status(404);
}

#[laravel::test(app = create)]
async fn what_waits_holds_part_of_the_limit_until_it_is_taken_back(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, transport()).await;
    let ask = |amount: i64, tag: &'static str| {
        office.budi.upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", amount),
            "receipt",
            paper(tag),
        )
    };

    ask(450_000, "c1").await.assert_redirect_back_without_errors();
    ask(440_000, "c2").await.assert_redirect_back_without_errors();
    ask(200_000, "c3").await.assert_redirect_back_with_errors(&["amount"]);
    ask(500_001, "c4").await.assert_redirect_back_with_errors(&["amount"]);

    let first = mine(&app, &office.budi).await.pop().unwrap()["id"].as_u64().unwrap();
    office
        .budi
        .delete(&app, &format!("/reimbursements/claims/{first}"))
        .await
        .assert_redirect_back_without_errors();
    ask(200_000, "c5").await.assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn the_same_paper_or_the_same_claim_is_not_paid_twice(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, transport()).await;
    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", 100_000),
            "receipt",
            paper("same"),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-11", 120_000),
            "receipt",
            paper("same"),
        )
        .await
        .assert_redirect_back_with_errors(&["receipt"]);
    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", 100_000),
            "receipt",
            paper("other"),
        )
        .await
        .assert_redirect_back_with_errors(&["amount"]);

    // Turned down, its paper may be used again.
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    office
        .andi
        .put(
            &app,
            &decide,
            json!({ "approved": false, "level": 1, "note": "Bukan perjalanan dinas" }),
        )
        .await
        .assert_redirect_back_without_errors();
    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-11", 120_000),
            "receipt",
            paper("same"),
        )
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn the_category_decides_who_may_claim_what_and_with_which_paper(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let strict = category(
        &app,
        &office,
        json!({ "name": "Kacamata", "needs_receipt": true, "min_service_months": 36 }),
    )
    .await;
    let open = category(&app, &office, json!({ "name": "Parkir" })).await;

    // Budi has served 33 months.
    office
        .budi
        .upload(
            &app,
            "/reimbursements/claims",
            claim(strict, "2026-12-10", 100_000),
            "receipt",
            paper("g"),
        )
        .await
        .assert_redirect_back_with_errors(&["category_id"]);
    let post = |body: Value| office.budi.post(&app, "/reimbursements/claims", body);
    post(claim(open, "2026-12-15", 10_000))
        .await
        .assert_redirect_back_with_errors(&["expense_date"]);
    post(claim(open, "2026-10-01", 10_000))
        .await
        .assert_redirect_back_with_errors(&["expense_date"]);
    post(claim(open, "2026-12-10", 0))
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    post(claim(open, "2026-12-10", -5))
        .await
        .assert_redirect_back_with_errors(&["amount"]);
    post(claim(9999, "2026-12-10", 5_000))
        .await
        .assert_redirect_back_with_errors(&["category_id"]);
    post(claim(open, "2026-12-10", 5_000))
        .await
        .assert_redirect_back_without_errors();

    let archived = office
        .hr
        .delete(&app, &format!("/reimbursements/categories/{open}"))
        .await;
    archived.assert_redirect_back_without_errors();
    post(claim(open, "2026-12-09", 5_000))
        .await
        .assert_redirect_back_with_errors(&["category_id"]);
}

#[laravel::test(app = create)]
async fn only_whoever_keeps_reimbursement_changes_its_categories_and_nobody_answers_their_own_claim(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, transport()).await;

    office
        .budi
        .post(&app, "/reimbursements/categories", json!({ "name": "Mewah" }))
        .await
        .assert_status(403);
    office
        .hr
        .post(&app, "/reimbursements/categories", json!({ "name": "transport" }))
        .await
        .assert_redirect_back_with_errors(&["name"]);
    office
        .hr
        .put(
            &app,
            &format!("/reimbursements/categories/{transport}"),
            json!({ "name": "Transport", "per_claim": 0 }),
        )
        .await
        .assert_redirect_back_with_errors(&["per_claim"]);

    // Sari has no employee record yet, so there is nothing to ask for.
    office
        .hr
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", 100_000),
            "receipt",
            paper("hr"),
        )
        .await
        .assert_redirect_back_with_errors(&["category_id"]);

    employee("E-9", "Sari Wijaya", "2022-01-03", Some("sub-sari")).await;
    office
        .hr
        .upload(
            &app,
            "/reimbursements/claims",
            claim(transport, "2026-12-10", 100_000),
            "receipt",
            paper("hr"),
        )
        .await
        .assert_redirect_back_without_errors();
    let id = mine(&app, &office.hr).await[0]["id"].as_u64().unwrap();
    office
        .hr
        .put(
            &app,
            &format!("/reimbursements/request-decisions/{id}"),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    assert_eq!(mine(&app, &office.hr).await[0]["status"], "pending");
}

fn limited() -> Value {
    json!({ "name": "Transport", "per_claim": 500_000, "per_month": 1_000_000 })
}

async fn audit(action: &str) -> Vec<Value> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|entry| entry.meta.0)
            .collect()
    })
    .await
}

async fn told(name: &str) -> Vec<Value> {
    in_tenant("maju-jaya", async || {
        OutboxEvent::query()
            .filter(OutboxEvent::name.eq(name))
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.payload.0)
            .collect()
    })
    .await
}

/// Budi claims; the first thing waiting for Andi is its answer address.
async fn asked(app: &Application, office: &Office, category: u64, day: &str, amount: i64) -> String {
    office
        .budi
        .post(app, "/reimbursements/claims", claim(category, day, amount))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(app, "/approvals", "waiting").await;

    waiting.last().unwrap()["decide_url"].as_str().unwrap().to_owned()
}

#[laravel::test(app = create)]
async fn an_approver_may_agree_to_less_with_a_reason_and_everything_follows_the_agreed_sum(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, limited()).await;
    let decide = asked(&app, &office, transport, "2026-12-10", 400_000).await;

    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    assert_eq!(waiting[0]["adjustable"], 400_000);

    let answer = |body: Value| office.andi.put(&app, &decide, body);
    answer(json!({ "approved": true, "level": 1, "approved_amount": 0, "note": "Taksi pulang tidak ditanggung" }))
        .await
        .assert_redirect_back_with_errors(&["approved_amount"]);
    answer(json!({ "approved": true, "level": 1, "approved_amount": 400_001, "note": "Lebih besar" }))
        .await
        .assert_redirect_back_with_errors(&["approved_amount"]);
    answer(json!({ "approved": true, "level": 1, "approved_amount": 300_000 }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    answer(json!({ "approved": true, "level": 1, "approved_amount": 300_000, "note": "  " }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    let still = mine(&app, &office.budi).await.remove(0);
    assert_eq!(
        (still["status"].as_str(), still["approved_amount"].as_i64()),
        (Some("pending"), None)
    );
    assert!(audit("reimbursement.amount_adjusted").await.is_empty());

    answer(
        json!({ "approved": true, "level": 1, "approved_amount": 300_000, "note": "Taksi pulang tidak ditanggung" }),
    )
    .await
    .assert_redirect_back_without_errors();

    let line = mine(&app, &office.budi).await.remove(0);
    assert_eq!(line["status"], "approved");
    assert_eq!(
        (line["amount"].as_i64(), line["approved_amount"].as_i64()),
        (Some(400_000), Some(300_000))
    );
    assert_eq!(line["approval_note"], "Taksi pulang tidak ditanggung");

    // What is held against the month is what was agreed to: 300,000 + 500,000 + 200,000 is the limit.
    let ask = |amount: i64, day: &'static str| {
        office
            .budi
            .post(&app, "/reimbursements/claims", claim(transport, day, amount))
    };
    ask(500_000, "2026-12-09").await.assert_redirect_back_without_errors();
    ask(200_000, "2026-12-08").await.assert_redirect_back_without_errors();
    ask(1_000, "2026-12-07")
        .await
        .assert_redirect_back_with_errors(&["amount"]);

    let adjusted = audit("reimbursement.amount_adjusted").await;
    assert_eq!(adjusted.len(), 1);
    assert_eq!(
        (
            adjusted[0]["requested_amount"].as_i64(),
            adjusted[0]["from"].as_i64(),
            adjusted[0]["to"].as_i64()
        ),
        (Some(400_000), Some(400_000), Some(300_000))
    );
    let approved = audit("reimbursement.approved").await;
    assert_eq!(
        (
            approved[0]["requested_amount"].as_i64(),
            approved[0]["approved_amount"].as_i64()
        ),
        (Some(400_000), Some(300_000))
    );

    let id = line["id"].as_u64().unwrap();
    office
        .hr
        .post(
            &app,
            &format!("/reimbursements/payments/{id}"),
            json!({ "reference": "TRF-9" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let paid = told("hrms.reimbursement.paid.v1").await;
    assert_eq!(
        (
            paid[0]["amount"].as_i64(),
            paid[0]["requested_amount"].as_i64(),
            paid[0]["approved_amount"].as_i64()
        ),
        (Some(300_000), Some(400_000), Some(300_000))
    );
}

#[laravel::test(app = create)]
async fn an_answer_without_a_sum_agrees_to_what_was_asked_and_a_turn_down_agrees_to_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, limited()).await;

    let first = asked(&app, &office, transport, "2026-12-10", 100_000).await;
    office
        .andi
        .put(&app, &first, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    let second = asked(&app, &office, transport, "2026-12-11", 120_000).await;
    // Agreeing to the whole sum needs no reason, and a sum given with a turn down is not kept.
    office
        .andi
        .put(
            &app,
            &second,
            json!({ "approved": false, "level": 1, "approved_amount": 50_000, "note": "Tidak sesuai" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let third = asked(&app, &office, transport, "2026-12-12", 130_000).await;
    office
        .andi
        .put(
            &app,
            &third,
            json!({ "approved": true, "level": 1, "approved_amount": 130_000 }),
        )
        .await
        .assert_redirect_back_without_errors();

    let claims = mine(&app, &office.budi).await;
    let seen: Vec<(i64, &str, Option<i64>)> = claims
        .iter()
        .rev()
        .map(|one| {
            (
                one["amount"].as_i64().unwrap(),
                one["status"].as_str().unwrap(),
                one["approved_amount"].as_i64(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (100_000, "approved", Some(100_000)),
            (120_000, "rejected", None),
            (130_000, "approved", Some(130_000))
        ]
    );
    assert!(audit("reimbursement.amount_adjusted").await.is_empty());
}

#[laravel::test(app = create)]
async fn the_next_turn_keeps_what_an_earlier_one_agreed_to_and_may_raise_it_only_within_the_limits(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, limited()).await;
    office
        .hr
        .put(
            &app,
            "/approval-rules",
            json!({ "subject": "reimbursement", "levels": 1, "hr": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    let decide = asked(&app, &office, transport, "2026-12-10", 400_000).await;

    office
        .andi
        .put(
            &app,
            &decide,
            json!({ "approved": true, "level": 1, "approved_amount": 300_000, "note": "Sebagian pribadi" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let middle = mine(&app, &office.budi).await.remove(0);
    assert_eq!(
        (middle["status"].as_str(), middle["approved_amount"].as_i64()),
        (Some("pending"), Some(300_000))
    );
    let turn = office.hr.list(&app, "/approvals", "waiting").await.remove(0);
    assert_eq!(turn["history"][0]["approved"], true);
    assert!(
        turn["history"][0]["note"]
            .as_str()
            .unwrap()
            .contains("Disetujui Rp 300.000 dari Rp 400.000")
    );

    // The month now holds 300,000 of this claim and a full 500,000 + 200,000 of others.
    for (day, amount) in [("2026-12-09", 500_000), ("2026-12-08", 200_000)] {
        office
            .budi
            .post(&app, "/reimbursements/claims", claim(transport, day, amount))
            .await
            .assert_redirect_back_without_errors();
    }
    let hr_turn = turn["decide_url"].as_str().unwrap();
    office
        .hr
        .put(
            &app,
            hr_turn,
            json!({ "approved": true, "level": 2, "approved_amount": 400_000 }),
        )
        .await
        .assert_redirect_back_with_errors(&["approved_amount"]);
    assert_eq!(
        mine(&app, &office.budi).await.pop().unwrap()["approved_amount"],
        300_000
    );

    office
        .hr
        .put(&app, hr_turn, json!({ "approved": true, "level": 2 }))
        .await
        .assert_redirect_back_without_errors();
    let done = mine(&app, &office.budi).await.pop().unwrap();
    assert_eq!(
        (done["status"].as_str(), done["approved_amount"].as_i64()),
        (Some("approved"), Some(300_000))
    );
}

/// Commits what the connection in use has written, and leaves it as the test expects it: in a
/// transaction, at the savepoint each checkout of it starts from.
async fn commit() {
    db::query!("COMMIT; BEGIN; SAVEPOINT laravel_checkout")
        .unprepared()
        .await
        .unwrap();
}

#[laravel::test(app = create)]
async fn one_receipt_sent_by_two_people_at_once_is_taken_once(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let transport = category(&app, &office, transport()).await;
    // A test keeps each connection in a transaction it never commits. The setup is committed here, so
    // that a second connection, signed in as the application is, sees it and the two senders are
    // really apart. The databases are the test's own and are dropped after it.
    let signed_in: Option<String> = in_tenant("maju-jaya", async || {
        commit().await;

        db::query!("SELECT concat_ws(' ', current_database(), current_user)")
            .scalar()
            .await
            .unwrap()
    })
    .await;
    let signed_in = signed_in.unwrap();
    let (database, role) = signed_in.split_once(' ').unwrap();
    let mut url = crate::testing::server();
    url.set_path(database);
    url.set_username(role).unwrap();
    url.set_password(Some(crate::testing::SHARED_PASSWORD)).unwrap();
    db::manager().add_connection(
        "first-sender".to_owned(),
        ConnectionConfig::new(url.as_str())
            .max_connections(1)
            .initialize("SET search_path TO hrms"),
    );
    // The use case is asked directly, as the web and the API both do.
    let ask = async |sub: &str| {
        let user = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let asked = Asking {
            category_id: transport,
            amount: 250_000,
            expense_date: date(2026, 12, 10),
            description: "Taksi".to_owned(),
            receipt: Some(Receipt {
                name: "struk.jpg".to_owned(),
                contents: b"one paper".to_vec(),
            }),
        };

        request_reimbursement::request(&ports(), &tenant().await, &user, asked)
            .await
            .unwrap()
    };
    // The first claim stays uncommitted while the second is sent, so that the two are at once.
    let sent = tokio::sync::Notify::new();
    let first = db::using_connection(
        "first-sender".to_owned(),
        Box::pin(async {
            let made = ask(office.budi.sub).await;
            sent.notify_one();
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            commit().await;

            made.map(|claim| claim.id)
        }),
    );
    let second = async {
        sent.notified().await;
        in_tenant("maju-jaya", async || ask(office.andi.sub).await).await
    };
    let (first, second) = tokio::join!(first, second);

    assert!(first.is_ok(), "{first:?}");
    assert!(
        matches!(second, Err(ReimbursementRefusal::DuplicateReceipt)),
        "{second:?}"
    );
}
