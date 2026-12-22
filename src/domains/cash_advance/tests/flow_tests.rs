//! A cash advance from asking to being paid back.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::cash_advance::infrastructure::postgres_cash_advance_repository::PostgresCashAdvanceRepository;
use crate::domains::cash_advance::{AdvanceStatus, CashAdvanceRepository as _};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::api::{body, get};
use crate::testing::fixtures::workforce::{Person, SELF, employee, joins, leaves, reports_to, tenant};
use crate::testing::fixtures::{bearers, create, in_tenant, platform};

const HR: [&str; 2] = [permission::CASH_ADVANCE_MANAGE, permission::SELF_VIEW];
const FINANCE: [&str; 2] = [permission::PAYROLL_MANAGE, permission::SELF_VIEW];

struct Office {
    hr: Person,
    finance: Person,
    budi: Person,
    andi: Person,
}

/// Monday 14 December 2026. Budi reports to Andi and earns 10 million a month in basic wage and
/// fixed allowance; Andi has no salary on record.
async fn office(app: &Application, platform: &FakePlatform) -> Office {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-andi", "Andi Pratama");
    joins(platform, "sub-fina", "Fina Rahma");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let finance = Person::with(app, platform, "sub-fina", &FINANCE).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    finance
        .post(
            app,
            "/payroll/salaries",
            json!({
                "employee_id": budi_id,
                "effective_from": "2026-01-01",
                "basic": 8_000_000,
                "fixed_allowance": 2_000_000,
                "variable_allowance": 3_000_000,
            }),
        )
        .await
        .assert_redirect_back_without_errors();

    Office {
        hr,
        finance,
        budi,
        andi,
    }
}

fn ask(principal: i64, tenor: u8) -> Value {
    json!({ "principal": principal, "tenor": tenor, "reason": "Biaya sekolah anak" })
}

async fn advances(app: &Application, who: &Person) -> Vec<Value> {
    who.list(app, "/cash-advances", "advances").await
}

/// Budi asks, and Andi agrees.
async fn agreed(app: &Application, office: &Office, principal: i64, tenor: u8) -> u64 {
    office
        .budi
        .post(app, "/cash-advances/requests", ask(principal, tenor))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(app, "/approvals", "waiting").await;
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    office
        .andi
        .put(app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();

    advances(app, &office.budi).await.remove(0)["id"].as_u64().unwrap()
}

fn payout() -> Value {
    json!({ "on": "2026-12-14", "reference": "TRF-1" })
}

/// The API has no route to answer this kind, so it must not be offered there: a client that took it
/// for another kind would answer whichever request of that kind shares the number.
#[laravel::test(app = create)]
async fn an_advance_waiting_is_not_offered_to_the_api(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let _api = bearers();

    office
        .budi
        .post(&app, "/cash-advances/requests", ask(3_000_000, 3))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(office.andi.list(&app, "/approvals", "waiting").await.len(), 1);

    let offered = get(&app, "sub-andi", "/approvals").await;
    offered.assert_ok();
    assert_eq!(body(&offered)["data"], json!([]));
}

#[laravel::test(app = create)]
async fn an_advance_is_asked_agreed_to_paid_out_and_scheduled_from_next_month(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    office
        .budi
        .post(&app, "/cash-advances/requests", ask(3_000_000, 3))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    assert_eq!(waiting[0]["subject"], "cash_advance");
    assert_eq!(waiting[0]["title"], "Kasbon Budi Santoso");
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    assert!(decide.starts_with("/cash-advances/request-decisions/"));
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();

    let line = advances(&app, &office.budi).await.remove(0);
    assert_eq!(line["status"], "approved");
    let id = line["id"].as_u64().unwrap();
    let path = format!("/cash-advances/disbursements/{id}");
    office.budi.post(&app, &path, payout()).await.assert_status(403);
    office
        .finance
        .post(&app, &path, json!({ "on": "2026-12-15", "reference": "TRF-1" }))
        .await
        .assert_redirect_back_with_errors(&["on"]);
    office
        .finance
        .post(&app, &path, payout())
        .await
        .assert_redirect_back_without_errors();

    let paid = advances(&app, &office.budi).await.remove(0);
    assert_eq!(paid["status"], "active");
    assert_eq!(paid["remaining"], 3_000_000);
    let rows: Vec<(&str, i64)> = paid["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["period"].as_str().unwrap(), one["amount"].as_i64().unwrap()))
        .collect();
    assert_eq!(
        rows,
        [("2027-01", 1_000_000), ("2027-02", 1_000_000), ("2027-03", 1_000_000)]
    );
    office
        .hr
        .post(&app, &path, payout())
        .await
        .assert_redirect_back_with_errors(&["reference"]);
}

#[laravel::test(app = create)]
async fn a_request_is_held_to_the_ceiling_the_tenor_and_one_open_advance(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let post = |body: Value| office.budi.post(&app, "/cash-advances/requests", body);

    post(ask(30_000_001, 6))
        .await
        .assert_redirect_back_with_errors(&["principal"]);
    post(ask(0, 6)).await.assert_redirect_back_with_errors(&["principal"]);
    post(ask(3_000_000, 13))
        .await
        .assert_redirect_back_with_errors(&["tenor"]);
    post(ask(3_000_000, 0))
        .await
        .assert_redirect_back_with_errors(&["tenor"]);
    post(ask(30_000_000, 12)).await.assert_redirect_back_without_errors();
    post(ask(1_000_000, 2))
        .await
        .assert_redirect_back_with_errors(&["principal"]);
}

/// Several may be open at once, up to 3, under a ceiling of 3 times 10 million.
async fn several_at_once(app: &Application, office: &Office, ceiling_months: u8) {
    office
        .hr
        .put(
            app,
            "/cash-advances/policy",
            json!({ "ceiling_months": ceiling_months, "max_tenor": 12, "max_open": 3, "min_service_months": 3, "deduction_percent": 50 }),
        )
        .await
        .assert_redirect_back_without_errors();
}

async fn available(app: &Application, who: &Person) -> Value {
    who.get(app, "/cash-advances")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("available")
        .cloned()
        .expect("the room left")
}

#[laravel::test(app = create)]
async fn what_is_asked_agreed_and_still_owed_counts_against_one_ceiling(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    several_at_once(&app, &office, 3).await;
    let post = |amount: i64| office.budi.post(&app, "/cash-advances/requests", ask(amount, 2));
    assert_eq!(available(&app, &office.budi).await, 30_000_000);

    // Agreed to and not paid out.
    let first = agreed(&app, &office, 20_000_000, 2).await;
    assert_eq!(available(&app, &office.budi).await, 10_000_000);
    post(10_000_001).await.assert_redirect_back_with_errors(&["principal"]);
    // Waiting.
    post(4_000_000).await.assert_redirect_back_without_errors();
    assert_eq!(available(&app, &office.budi).await, 6_000_000);
    post(6_000_001).await.assert_redirect_back_with_errors(&["principal"]);

    // Being taken back: only what is still owed of its principal counts.
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{first}"), payout())
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(available(&app, &office.budi).await, 6_000_000);
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        let rows = PostgresCashAdvanceRepository
            .installments_of(scope, &[first])
            .await
            .unwrap();
        PostgresCashAdvanceRepository
            .attach(scope, &[rows[0].id], 1)
            .await
            .unwrap();
        PostgresCashAdvanceRepository.deduct(scope, 1).await.unwrap();
    })
    .await;
    assert_eq!(available(&app, &office.budi).await, 16_000_000);
    post(16_000_000).await.assert_redirect_back_without_errors();
    assert_eq!(available(&app, &office.budi).await, 0);
}

#[laravel::test(app = create)]
async fn what_is_left_to_borrow_is_told_to_the_borrower_only(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(3_000_000, 3))
        .await
        .assert_redirect_back_without_errors();

    // HR keeps the book and has no record of their own.
    let book = office
        .hr
        .get(&app, "/cash-advances")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("book")
        .cloned()
        .unwrap()
        .to_string();
    assert!(!book.contains("27000000"), "{book}");
    assert_eq!(available(&app, &office.hr).await, Value::Null);
    // No salary on record, so no ceiling.
    assert_eq!(available(&app, &office.andi).await, Value::Null);
}

#[laravel::test(app = create)]
async fn agreeing_is_held_to_the_ceiling_too(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    several_at_once(&app, &office, 3).await;
    for amount in [6_000_000, 7_000_000] {
        office
            .budi
            .post(&app, "/cash-advances/requests", ask(amount, 2))
            .await
            .assert_redirect_back_without_errors();
    }
    // The terms are tightened to 10 million while both wait.
    several_at_once(&app, &office, 1).await;
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    let urls: Vec<String> = waiting
        .iter()
        .map(|one| one["decide_url"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(urls.len(), 2);
    let ids: Vec<u64> = urls
        .iter()
        .map(|url| url.rsplit('/').next().unwrap().parse().unwrap())
        .collect();

    for url in &urls {
        office
            .andi
            .put(&app, url, json!({ "approved": true, "level": 1 }))
            .await
            .assert_redirect_back_with_errors(&["decision"]);
    }
    assert_eq!(status_of(ids[0]).await, AdvanceStatus::Pending);
    assert_eq!(status_of(ids[1]).await, AdvanceStatus::Pending);

    // Turning one down is never held back, and the other then fits.
    office
        .andi
        .put(
            &app,
            &urls[0],
            json!({ "approved": false, "level": 1, "note": "Melewati batas" }),
        )
        .await
        .assert_redirect_back_without_errors();
    office
        .andi
        .put(&app, &urls[1], json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(status_of(ids[1]).await, AdvanceStatus::Approved);
}

#[laravel::test(app = create)]
async fn the_ceiling_follows_the_wage_not_the_allowances_that_vary(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    // 3 x (8 million basic + 2 million fixed); the 3 million variable allowance does not count.
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(39_000_000, 12))
        .await
        .assert_redirect_back_with_errors(&["principal"]);
}

#[laravel::test(app = create)]
async fn those_without_a_salary_or_without_service_enough_may_not_ask(app: Application) {
    let platform = platform();
    joins(&platform, "sub-eka", "Eka Putra");
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let eka = Person::with(&app, &platform, "sub-eka", &SELF).await;
    employee("E-5", "Eka Putra", "2026-11-01", Some("sub-eka")).await;

    office
        .andi
        .post(&app, "/cash-advances/requests", ask(1_000_000, 2))
        .await
        .assert_redirect_back_with_errors(&["principal"]);
    eka.post(&app, "/cash-advances/requests", ask(1_000_000, 2))
        .await
        .assert_redirect_back_with_errors(&["principal"]);
}

#[laravel::test(app = create)]
async fn a_request_is_taken_back_only_by_who_asked_it_and_only_while_it_waits(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(2_000_000, 4))
        .await
        .assert_redirect_back_without_errors();
    let id = advances(&app, &office.budi).await.remove(0)["id"].as_u64().unwrap();
    let path = format!("/cash-advances/requests/{id}");

    office
        .andi
        .delete(&app, &path)
        .await
        .assert_redirect_back_with_errors(&["advance"]);
    office
        .budi
        .delete(&app, &path)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(advances(&app, &office.budi).await[0]["status"], "cancelled");
    office
        .budi
        .delete(&app, &path)
        .await
        .assert_redirect_back_with_errors(&["advance"]);
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(2_000_000, 4))
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn paying_off_early_settles_the_rest_and_frees_the_borrower(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{id}"), payout())
        .await
        .assert_redirect_back_without_errors();
    let path = format!("/cash-advances/settlements/{id}");

    office
        .budi
        .post(&app, &path, json!({ "reference": "TUNAI-1" }))
        .await
        .assert_status(403);
    office
        .hr
        .post(&app, &path, json!({ "reference": "TUNAI-1" }))
        .await
        .assert_redirect_back_without_errors();
    let line = advances(&app, &office.budi).await.remove(0);
    assert_eq!(line["status"], "settled");
    assert_eq!(line["remaining"], 0);
    assert!(
        line["installments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one["status"] == "settled")
    );
    office
        .hr
        .post(&app, &path, json!({ "reference": "TUNAI-2" }))
        .await
        .assert_redirect_back_with_errors(&["reference"]);
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(1_000_000, 2))
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn what_the_pay_could_not_carry_is_moved_to_the_end_or_waived_with_a_reason(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{id}"), payout())
        .await
        .assert_redirect_back_without_errors();
    let installments = advances(&app, &office.budi).await.remove(0)["installments"]
        .as_array()
        .unwrap()
        .clone();
    let (first, second, third) = (
        installments[0]["id"].as_u64().unwrap(),
        installments[1]["id"].as_u64().unwrap(),
        installments[2]["id"].as_u64().unwrap(),
    );
    let postpone = |installment: u64| format!("/cash-advances/postponements/{installment}");
    let waive = |installment: u64| format!("/cash-advances/waivers/{installment}");

    office
        .finance
        .post(&app, &postpone(first), json!({}))
        .await
        .assert_redirect_back_with_errors(&["installment"]);
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        PostgresCashAdvanceRepository
            .fail(scope, &[first, second], 1)
            .await
            .unwrap();
    })
    .await;

    office
        .budi
        .post(&app, &postpone(first), json!({}))
        .await
        .assert_status(403);
    office
        .finance
        .post(&app, &postpone(first), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .finance
        .post(&app, &waive(second), json!({ "reason": " " }))
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    office
        .finance
        .post(&app, &waive(second), json!({ "reason": "Gaji bulan itu kurang" }))
        .await
        .assert_redirect_back_without_errors();
    office
        .finance
        .post(&app, &waive(third), json!({ "reason": "Belum gagal" }))
        .await
        .assert_redirect_back_with_errors(&["installment"]);

    let line = advances(&app, &office.budi).await.remove(0);
    let states: Vec<(&str, &str, i64)> = line["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["period"].as_str().unwrap(),
                one["status"].as_str().unwrap(),
                one["amount"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        states,
        [
            ("2027-01", "waived", 1_000_000),
            ("2027-02", "waived", 1_000_000),
            ("2027-03", "scheduled", 1_000_000),
            ("2027-04", "scheduled", 1_000_000),
        ]
    );
    assert_eq!(line["remaining"], 2_000_000);
}

#[laravel::test(app = create)]
async fn only_who_keeps_the_terms_changes_them_and_they_hold_for_the_next_request(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let terms = json!({
        "ceiling_months": 2,
        "max_tenor": 6,
        "max_open": 2,
        "min_service_months": 3,
        "deduction_percent": 40,
    });

    office
        .finance
        .put(&app, "/cash-advances/policy", terms.clone())
        .await
        .assert_status(403);
    office
        .hr
        .put(&app, "/cash-advances/policy", json!({ "ceiling_months": 25, "max_tenor": 6, "max_open": 2, "min_service_months": 3, "deduction_percent": 40 }))
        .await
        .assert_redirect_back_with_errors(&["ceiling_months"]);
    office
        .hr
        .put(&app, "/cash-advances/policy", terms)
        .await
        .assert_redirect_back_without_errors();

    let policy = office
        .budi
        .get(&app, "/cash-advances")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("policy")
        .cloned()
        .expect("the terms");
    assert_eq!(
        (policy["max_tenor"].as_u64(), policy["deduction_percent"].as_u64()),
        (Some(6), Some(40))
    );
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(1_000_000, 7))
        .await
        .assert_redirect_back_with_errors(&["tenor"]);
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(20_000_001, 6))
        .await
        .assert_redirect_back_with_errors(&["principal"]);
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(20_000_000, 6))
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn the_book_is_for_those_who_keep_it_and_each_one_sees_their_own_advances(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(2_000_000, 4))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(office.hr.list(&app, "/cash-advances", "book").await.len(), 1);
    assert_eq!(office.finance.list(&app, "/cash-advances", "book").await.len(), 1);
    assert!(office.budi.list(&app, "/cash-advances", "book").await.is_empty());
    assert!(advances(&app, &office.andi).await.is_empty());
    assert_eq!(advances(&app, &office.budi).await.len(), 1);
}

/// The terms with interest, and room for two open advances so that two may be told apart.
fn with_interest(bps: u16, most: u16) -> Value {
    json!({
        "ceiling_months": 3,
        "max_tenor": 12,
        "max_open": 2,
        "min_service_months": 3,
        "deduction_percent": 50,
        "interest_bps_per_year": bps,
        "max_interest_bps": most,
    })
}

async fn set_terms(app: &Application, office: &Office, terms: Value) {
    office
        .hr
        .put(app, "/cash-advances/policy", terms)
        .await
        .assert_redirect_back_without_errors();
}

fn rows(line: &Value) -> Vec<(i64, i64, i64)> {
    line["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["amount"].as_i64().unwrap(),
                one["principal"].as_i64().unwrap(),
                one["interest"].as_i64().unwrap(),
            )
        })
        .collect()
}

async fn entries(action: &str) -> Vec<Value> {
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

#[laravel::test(app = create)]
async fn the_rate_may_not_pass_the_ceiling_and_the_ceiling_has_a_ceiling(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    office
        .finance
        .put(&app, "/cash-advances/policy", with_interest(1200, 2400))
        .await
        .assert_status(403);
    office
        .hr
        .put(&app, "/cash-advances/policy", with_interest(2401, 2400))
        .await
        .assert_redirect_back_with_errors(&["interest_bps_per_year"]);
    office
        .hr
        .put(&app, "/cash-advances/policy", with_interest(1200, 10_001))
        .await
        .assert_redirect_back_with_errors(&["max_interest_bps"]);
    office
        .hr
        .put(&app, "/cash-advances/policy", with_interest(3000, 3000))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .put(&app, "/cash-advances/policy", with_interest(0, 0))
        .await
        .assert_redirect_back_without_errors();

    let policy = office
        .budi
        .get(&app, "/cash-advances")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("policy")
        .cloned()
        .expect("the terms");
    assert_eq!(
        (
            policy["interest_bps_per_year"].as_u64(),
            policy["max_interest_bps"].as_u64()
        ),
        (Some(0), Some(0))
    );
    assert_eq!(
        entries("cash_advance.policy_saved").await.last().unwrap()["max_interest_bps"],
        0
    );
}

#[laravel::test(app = create)]
async fn without_a_rate_nothing_is_added_and_with_one_each_installment_takes_its_share(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let plain = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{plain}"), payout())
        .await
        .assert_redirect_back_without_errors();
    let line = advances(&app, &office.budi).await.remove(0);
    assert_eq!(
        (line["interest_bps"].as_u64(), line["interest_total"].as_i64()),
        (Some(0), Some(0))
    );
    assert_eq!(
        rows(&line),
        [
            (1_000_000, 1_000_000, 0),
            (1_000_000, 1_000_000, 0),
            (1_000_000, 1_000_000, 0)
        ]
    );
    office
        .hr
        .post(
            &app,
            &format!("/cash-advances/settlements/{plain}"),
            json!({ "reference": "TUNAI-0" }),
        )
        .await
        .assert_redirect_back_without_errors();

    set_terms(&app, &office, with_interest(1200, 2400)).await;
    let id = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{id}"), payout())
        .await
        .assert_redirect_back_without_errors();

    let line = advances(&app, &office.budi).await.remove(0);
    assert_eq!(
        (line["interest_bps"].as_u64(), line["interest_total"].as_i64()),
        (Some(1200), Some(90_000))
    );
    assert_eq!(
        rows(&line),
        [
            (1_030_000, 1_000_000, 30_000),
            (1_030_000, 1_000_000, 30_000),
            (1_030_000, 1_000_000, 30_000)
        ]
    );
    assert_eq!(line["remaining"], 3_090_000);
    let disbursed = told("hrms.cash_advance.disbursed.v1").await;
    assert_eq!(
        (
            disbursed[1]["interest_bps"].as_u64(),
            disbursed[1]["interest_total"].as_i64(),
            disbursed[1]["total"].as_i64()
        ),
        (Some(1200), Some(90_000), Some(3_090_000))
    );
    assert_eq!(entries("cash_advance.disbursed").await[1]["interest_total"], 90_000);
}

#[laravel::test(app = create)]
async fn the_rate_is_the_one_at_the_payout_and_later_changes_leave_an_advance_as_it_is(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    set_terms(&app, &office, with_interest(1200, 2400)).await;

    let first = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{first}"), payout())
        .await
        .assert_redirect_back_without_errors();
    let second = agreed(&app, &office, 1_200_000, 12).await;
    set_terms(&app, &office, with_interest(1800, 2400)).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{second}"), payout())
        .await
        .assert_redirect_back_without_errors();

    let lines = advances(&app, &office.budi).await;
    let find = |id: u64| lines.iter().find(|one| one["id"] == id).unwrap();
    assert_eq!(find(first)["interest_bps"], 1200);
    assert_eq!(find(first)["interest_total"], 90_000);
    assert_eq!(rows(find(first))[0], (1_030_000, 1_000_000, 30_000));
    assert_eq!(find(second)["interest_bps"], 1800);
    // 1,200,000 x 18% x 12/12 = 216,000, 18,000 a month.
    assert_eq!(find(second)["interest_total"], 216_000);
    assert_eq!(rows(find(second))[0], (118_000, 100_000, 18_000));
}

#[laravel::test(app = create)]
async fn an_approver_reads_the_rate_and_what_it_comes_to_beside_the_request(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    office
        .budi
        .post(&app, "/cash-advances/requests", ask(3_000_000, 3))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    assert!(
        waiting[0]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|check| check["label"] != "Bunga")
    );
    assert!(!waiting[0]["detail"].as_str().unwrap().contains("termasuk bunga"));
    let id = advances(&app, &office.budi).await.remove(0)["id"].as_u64().unwrap();
    office
        .budi
        .delete(&app, &format!("/cash-advances/requests/{id}"))
        .await
        .assert_redirect_back_without_errors();

    set_terms(&app, &office, with_interest(1200, 2400)).await;
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(3_000_000, 3))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    let rate = waiting[0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["label"] == "Bunga")
        .expect("the rate is shown");
    let said = rate["value"].as_str().unwrap();
    assert!(said.contains("12%") && said.contains("Rp 90.000"), "{said}");
    assert!(waiting[0]["detail"].as_str().unwrap().contains("termasuk bunga"));
}

#[laravel::test(app = create)]
async fn paying_off_early_asks_the_principal_and_the_interest_fallen_due_and_spares_the_rest(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    set_terms(&app, &office, with_interest(1200, 2400)).await;

    // Paid out today, the first installment is in January: nothing of the interest has fallen due.
    let early = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{early}"), payout())
        .await
        .assert_redirect_back_without_errors();
    let before = advances(&app, &office.budi).await.remove(0);
    assert_eq!(
        (before["payoff"].as_i64(), before["interest_spared"].as_i64()),
        (Some(3_000_000), Some(90_000))
    );
    office
        .hr
        .post(
            &app,
            &format!("/cash-advances/settlements/{early}"),
            json!({ "reference": "TUNAI-1" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let settled = advances(&app, &office.budi).await.remove(0);
    assert_eq!(
        (settled["status"].as_str(), settled["payoff"].as_i64()),
        (Some("settled"), None)
    );
    let notes: Vec<&str> = settled["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["note"].as_str().unwrap())
        .collect();
    assert!(
        notes
            .iter()
            .all(|note| note.starts_with("Dilunasi lebih awal; bunga Rp 30.000 dibebaskan")),
        "{notes:?}"
    );
    let meta = entries("cash_advance.settled_early").await.remove(0);
    assert_eq!(
        (
            meta["remaining"].as_i64(),
            meta["interest_due"].as_i64(),
            meta["interest_waived"].as_i64()
        ),
        (Some(3_000_000), Some(0), Some(90_000))
    );

    // Paid out in November, December's installment has fallen due and its interest is asked.
    let late = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(
            &app,
            &format!("/cash-advances/disbursements/{late}"),
            json!({ "on": "2026-11-20", "reference": "TRF-2" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let due = advances(&app, &office.budi).await.remove(0);
    assert_eq!(
        (due["payoff"].as_i64(), due["interest_spared"].as_i64()),
        (Some(3_030_000), Some(60_000))
    );
    office
        .hr
        .post(
            &app,
            &format!("/cash-advances/settlements/{late}"),
            json!({ "reference": "TUNAI-2" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let notes: Vec<String> = advances(&app, &office.budi).await.remove(0)["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["note"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(notes[0], "Dilunasi lebih awal");
    assert!(
        notes[2].starts_with("Dilunasi lebih awal; bunga Rp 30.000 dibebaskan"),
        "{notes:?}"
    );

    let meta = entries("cash_advance.settled_early").await.remove(1);
    assert_eq!(
        (
            meta["remaining"].as_i64(),
            meta["principal"].as_i64(),
            meta["interest_due"].as_i64(),
            meta["interest_waived"].as_i64()
        ),
        (Some(3_030_000), Some(3_000_000), Some(30_000), Some(60_000))
    );
    let event = told("hrms.cash_advance.settled.v1").await.remove(1);
    assert_eq!(
        (event["remaining"].as_i64(), event["interest_waived"].as_i64()),
        (Some(3_030_000), Some(60_000))
    );
}

#[laravel::test(app = create)]
async fn a_postponed_installment_comes_back_at_the_end_with_the_same_share_of_interest(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    set_terms(&app, &office, with_interest(1200, 2400)).await;
    let id = agreed(&app, &office, 3_000_000, 3).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{id}"), payout())
        .await
        .assert_redirect_back_without_errors();
    let first = advances(&app, &office.budi).await.remove(0)["installments"][0]["id"]
        .as_u64()
        .unwrap();
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        PostgresCashAdvanceRepository.fail(scope, &[first], 1).await.unwrap();
    })
    .await;

    office
        .finance
        .post(&app, &format!("/cash-advances/postponements/{first}"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    let line = advances(&app, &office.budi).await.remove(0);
    let last = rows(&line).pop().unwrap();
    assert_eq!(last, (1_030_000, 1_000_000, 30_000));
    assert_eq!(line["installments"].as_array().unwrap().len(), 4);
}

/// Whoever answers need not be allowed to know what the person earns, and the ceiling is a
/// multiple of it.
#[laravel::test(app = create)]
async fn what_an_approver_reads_does_not_give_the_salary_away(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(3_000_000, 3))
        .await
        .assert_redirect_back_without_errors();

    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    let read = waiting[0].to_string();
    // Three times 10 million.
    assert!(!read.contains("30.000.000") && !read.contains("30000000"), "{read}");
    assert_eq!(
        waiting[0]["checks"][0],
        json!({ "label": "Batas kasbon", "value": "Rp 3.000.000, masih dalam batas", "ok": true })
    );
}

async fn status_of(id: u64) -> AdvanceStatus {
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);

        PostgresCashAdvanceRepository
            .find(scope, id)
            .await
            .unwrap()
            .unwrap()
            .status
    })
    .await
}

#[laravel::test(app = create)]
async fn nothing_more_is_lent_to_someone_who_has_left(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    office
        .hr
        .put(
            &app,
            "/cash-advances/policy",
            json!({ "ceiling_months": 3, "max_tenor": 12, "max_open": 3, "min_service_months": 3, "deduction_percent": 50 }),
        )
        .await
        .assert_redirect_back_without_errors();
    let paid = agreed(&app, &office, 1_000_000, 2).await;
    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{paid}"), payout())
        .await
        .assert_redirect_back_without_errors();
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(2_000_000, 2))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_without_errors();
    let agreed_to: u64 = decide.rsplit('/').next().unwrap().parse().unwrap();
    office
        .budi
        .post(&app, "/cash-advances/requests", ask(3_000_000, 2))
        .await
        .assert_redirect_back_without_errors();
    let waiting = office.andi.list(&app, "/approvals", "waiting").await;
    let decide = waiting[0]["decide_url"].as_str().unwrap().to_owned();
    let asked: u64 = decide.rsplit('/').next().unwrap().parse().unwrap();

    // Budi is the first employee on record.
    leaves(1).await;

    office
        .finance
        .post(&app, &format!("/cash-advances/disbursements/{agreed_to}"), payout())
        .await
        .assert_redirect_back_with_errors(&["reference"]);
    office
        .andi
        .put(&app, &decide, json!({ "approved": true, "level": 1 }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    assert_eq!(status_of(agreed_to).await, AdvanceStatus::Approved);

    app.command("cash-advances:close-departed").await.assert_successful();

    assert_eq!(status_of(agreed_to).await, AdvanceStatus::Cancelled);
    assert_eq!(status_of(asked).await, AdvanceStatus::Cancelled);
    // What was paid out is still owed.
    assert_eq!(status_of(paid).await, AdvanceStatus::Active);
    assert!(office.andi.list(&app, "/approvals", "waiting").await.is_empty());
}
