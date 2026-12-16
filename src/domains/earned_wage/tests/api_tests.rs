//! Earned wage from a phone: what one may draw, the terms agreed to by version, a withdrawal sent
//! under a key so that losing the answer cannot draw twice, and nothing of anyone else's.

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::flow_tests::{office, switch_on};
use crate::testing::fixtures::api::{body, get, post};
use crate::testing::fixtures::workforce::{Person, joins};
use crate::testing::fixtures::{bearers, create, platform};

const BASE: &str = "/earned-wage";

async fn data(app: &Application, sub: &str, path: &str) -> Value {
    let answer = get(app, sub, path).await;
    answer.assert_ok();

    body(&answer)["data"].clone()
}

fn asking(amount: i64) -> Value {
    json!({ "amount": amount })
}

#[laravel::test(app = create)]
async fn it_is_off_until_the_company_switches_it_on_and_says_so_in_words(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let _office = office(&app, &platform).await;
    drop(web);
    let _api = bearers();

    let summary = data(&app, "sub-budi", BASE).await;
    assert_eq!(summary["enabled"], false);
    assert_eq!(summary["blocked"]["code"], "not_enabled");
    assert!(
        summary["blocked"]["message"]
            .as_str()
            .unwrap()
            .contains("belum mengaktifkan")
    );
    assert_eq!(summary["available"], 0);

    let consent = post(
        &app,
        "sub-budi",
        &format!("{BASE}/consents"),
        "consent-1",
        json!({ "terms_version": 1 }),
    )
    .await;
    consent.assert_status(422);
    let draw = post(
        &app,
        "sub-budi",
        &format!("{BASE}/withdrawals"),
        "draw-0001",
        asking(500_000),
    )
    .await;
    draw.assert_status(422);
    assert!(body(&draw)["error"]["fields"]["amount"].is_array(), "{}", draw.text());
    let none = data(&app, "sub-budi", &format!("{BASE}/withdrawals")).await;
    assert_eq!(none, json!([]));
}

#[laravel::test(app = create)]
async fn the_employee_reads_the_terms_agrees_and_draws_under_a_key_and_sees_only_their_own(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;
    // Someone with no right to see even their own pay.
    joins(&platform, "sub-andi", "Andi Pratama");
    Person::with(&app, &platform, "sub-andi", &[]).await;
    switch_on(&app, &office, json!({ "max_per_period": 5 })).await;
    drop(web);
    let _api = bearers();

    // Nobody without a token, and nobody without the right.
    app.get(format!("/api/v1/hrms{BASE}"))
        .header("accept", "application/json")
        .await
        .assert_status(401);
    get(&app, "sub-andi", BASE).await.assert_status(403);
    get(&app, "sub-andi", &format!("{BASE}/withdrawals"))
        .await
        .assert_status(403);
    post(
        &app,
        "sub-andi",
        &format!("{BASE}/withdrawals"),
        "draw-andi-1",
        asking(500_000),
    )
    .await
    .assert_status(403);

    let summary = data(&app, "sub-budi", BASE).await;
    assert_eq!(summary["linked"], true);
    assert_eq!(summary["enabled"], true);
    assert_eq!(summary["blocked"], Value::Null);
    assert_eq!(summary["consented"], false);
    assert_eq!(summary["period"], "2026-12");
    assert_eq!(summary["terms"]["version"], 1);
    assert_eq!(summary["terms"]["percent_cap"], 50);
    let lines: Vec<&str> = summary["terms"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap())
        .collect();
    assert!(lines.iter().any(|line| line.contains("50%")), "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("Rp 100.000") && line.contains("Rp 5.000.000")),
        "{lines:?}"
    );
    assert!(summary["available"].as_i64().unwrap() > 0);
    assert_eq!(summary["withdrawals"], json!([]));
    // Nothing of the provider, the secret or the company's own queue is given to a phone.
    let text = summary.to_string();
    for hidden in ["provider", "secret", "declared", "sandbox"] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }

    // The terms must be agreed to first, in the version in force.
    let early = post(
        &app,
        "sub-budi",
        &format!("{BASE}/withdrawals"),
        "draw-0001",
        asking(500_000),
    )
    .await;
    early.assert_status(422);
    assert!(
        body(&early)["error"]["fields"]["amount"][0]
            .as_str()
            .unwrap()
            .contains("Setujui syarat")
    );
    let stale = post(
        &app,
        "sub-budi",
        &format!("{BASE}/consents"),
        "consent-0",
        json!({ "terms_version": 7 }),
    )
    .await;
    stale.assert_status(422);
    assert!(body(&stale)["error"]["fields"]["terms_version"].is_array());
    for key in ["consent-1", "consent-2"] {
        let agreed = post(
            &app,
            "sub-budi",
            &format!("{BASE}/consents"),
            key,
            json!({ "terms_version": 1 }),
        )
        .await;
        agreed.assert_status(200);
        assert_eq!(body(&agreed)["data"]["consented"], true);
    }
    assert_eq!(data(&app, "sub-budi", BASE).await["consented"], true);

    // A write without its key is refused before anything is read.
    let keyless = app
        .post(format!("/api/v1/hrms{BASE}/withdrawals"))
        .token(crate::testing::fixtures::token_of("sub-budi"))
        .header("accept", "application/json")
        .json(asking(500_000))
        .await;
    keyless.assert_status(422);
    assert_eq!(body(&keyless)["error"]["code"], "idempotency_key_required");

    // The same key is one withdrawal, whoever asks again, and another sum under it is a conflict.
    let first = post(
        &app,
        "sub-budi",
        &format!("{BASE}/withdrawals"),
        "draw-0001",
        asking(500_000),
    )
    .await;
    first.assert_status(201);
    let made = body(&first)["data"]["withdrawal"].clone();
    assert_eq!(
        (made["status"].as_str(), made["amount"].as_i64()),
        (Some("paid"), Some(500_000))
    );
    let id = made["id"].as_u64().unwrap();
    let again = post(
        &app,
        "sub-budi",
        &format!("{BASE}/withdrawals"),
        "draw-0001",
        asking(500_000),
    )
    .await;
    again.assert_status(201);
    assert_eq!(body(&again)["data"]["withdrawal"]["id"], id);
    let other = post(
        &app,
        "sub-budi",
        &format!("{BASE}/withdrawals"),
        "draw-0001",
        asking(300_000),
    )
    .await;
    other.assert_status(409);
    assert_eq!(body(&other)["error"]["code"], "idempotency_conflict");
    let mine = data(&app, "sub-budi", &format!("{BASE}/withdrawals")).await;
    assert_eq!(mine.as_array().unwrap().len(), 1, "one withdrawal, not three");

    // What is over the limit is refused with the field that says so, and leaves the key free.
    let over = post(
        &app,
        "sub-budi",
        &format!("{BASE}/withdrawals"),
        "draw-0002",
        asking(4_900_000),
    )
    .await;
    over.assert_status(422);
    assert!(body(&over)["error"]["fields"]["amount"].is_array(), "{}", over.text());
    let none: Value = data(&app, "sub-budi", &format!("{BASE}/withdrawals")).await;
    assert_eq!(none.as_array().unwrap().len(), 1);

    // One's own withdrawals, with what pay takes back and nothing of the provider's.
    let listed = &none[0];
    assert_eq!(listed["id"], id);
    assert_eq!(listed["owed"], 500_000);
    assert_eq!(listed["repayment"], "open");
    let text = listed.to_string();
    for hidden in ["provider", "note", "reference", "who", "number", "needs_attention"] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    let shown = data(&app, "sub-budi", &format!("{BASE}/withdrawals/{id}")).await;
    assert_eq!(shown["id"], id);

    // Another employee gets no sign of it, nor does what was never there; Finance has no more
    // right to it through this door.
    let theirs = get(&app, "sub-citra", &format!("{BASE}/withdrawals/{id}")).await;
    theirs.assert_status(404);
    assert_eq!(body(&theirs)["error"]["code"], "not_found");
    get(&app, "sub-citra", &format!("{BASE}/withdrawals/99999"))
        .await
        .assert_status(404);
    assert_eq!(data(&app, "sub-citra", &format!("{BASE}/withdrawals")).await, json!([]));
    get(&app, "sub-sari", &format!("{BASE}/withdrawals/{id}"))
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn a_result_not_known_is_said_so_and_a_refusal_is_not_taken_from_pay(app: Application) {
    let platform = platform();
    let web = platform.serve();
    let office = office(&app, &platform).await;
    switch_on(&app, &office, json!({ "sandbox": "unknown", "max_per_period": 5 })).await;
    drop(web);
    let _api = bearers();
    post(
        &app,
        "sub-budi",
        &format!("{BASE}/consents"),
        "consent-1",
        json!({ "terms_version": 1 }),
    )
    .await
    .assert_status(200);

    let unknown = post(
        &app,
        "sub-budi",
        &format!("{BASE}/withdrawals"),
        "draw-0001",
        asking(500_000),
    )
    .await;
    unknown.assert_status(201);
    let made = &body(&unknown)["data"]["withdrawal"];
    assert_eq!(made["status"], "unknown");
    assert!(made["message"].as_str().is_some(), "something to tell the person");
    assert!(!made["message"].as_str().unwrap().contains("http"), "{made}");
    // What is not known still holds the limit, so waiting cannot draw twice.
    let summary = data(&app, "sub-budi", BASE).await;
    assert_eq!(summary["made_in_period"], 1);
}
