//! Punches a browser kept while there was no connection, sent later.

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::clock_tests::{OFFICE, morning, office, punches, roster_today, send, today};
use super::common::{MONDAY, at, entries};
use crate::domains::attendance::{Review, Source};
use crate::testing::fixtures::{create, platform};

fn kept(key: &str, device_at: Option<&str>) -> Value {
    let mut body = json!({ "latitude": OFFICE.0, "longitude": OFFICE.1, "accuracy": 12,
        "client_key": key, "offline": true });
    if let Some(time) = device_at {
        body["device_at"] = json!(at(MONDAY, time).to_string());
    }

    body
}

#[laravel::test(app = create)]
async fn a_punch_kept_offline_counts_when_it_was_made_and_waits_for_review(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    app.travel_to(at(MONDAY, "11:00"));
    office.andi.again(&app, &platform).await;

    for _ in 0..2 {
        send(&app, &office.andi, "in", kept("k1", Some("07:58")))
            .await
            .assert_redirect_back_without_errors();
    }

    let kept_punches = punches().await;
    assert_eq!(kept_punches.len(), 1);
    assert_eq!(kept_punches[0].source, Source::Offline);
    assert_eq!(kept_punches[0].review, Review::Pending);
    assert_eq!(kept_punches[0].received_at, at(MONDAY, "07:58"));
    assert_eq!(kept_punches[0].created_at, at(MONDAY, "11:00"));
    assert_eq!(today(&app, &office.andi).await[0]["clock_in"], "07:58");
    assert_eq!(entries("attendance.clocked_in").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_punch_kept_too_long_or_timed_ahead_of_the_server_is_refused(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    app.travel_to(at("2026-12-17", "08:00"));
    office.andi.again(&app, &platform).await;

    // More than 72 hours later, ahead of the server, and with no time at all.
    let late = kept("k1", Some("07:58"));
    let mut ahead = kept("k2", None);
    ahead["device_at"] = json!(at("2026-12-17", "08:06").to_string());
    for body in [late, ahead, kept("k3", None)] {
        send(&app, &office.andi, "in", body)
            .await
            .assert_redirect_back_with_errors(&["punch"]);
    }

    assert!(punches().await.is_empty());
}

/// From the root, or it would not be allowed to serve the attendance page.
#[laravel::test(app = create)]
async fn the_offline_worker_is_served_from_the_root(app: Application) {
    app.get("/sw.js").await.assert_ok();
}
