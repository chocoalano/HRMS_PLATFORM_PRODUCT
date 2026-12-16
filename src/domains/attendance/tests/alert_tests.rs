//! Telling people they have not clocked in, and letting go of old pictures.

use laravel::storage::{self, FakeDisk};
use laravel::testing::prelude::*;
use serde_json::json;

use super::clock_tests::{OFFICE, here, morning, office, punches, roster_today, send};
use super::common::{MONDAY, Person, SELF, at, employee, entries, joins, link, reports_to};
use crate::shared::notifications::InAppNotification;
use crate::testing::fixtures::{self as common, create, platform};

/// Who was told, in the order they were.
async fn told() -> Vec<(String, String)> {
    common::in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| (one.user_sub, one.title))
            .collect()
    })
    .await
}

fn files() -> FakeDisk {
    storage::fake("local").unwrap()
}

#[laravel::test(app = create)]
async fn someone_missing_past_tolerance_is_told_once_with_their_manager(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    joins(&platform, "sub-rina", "Rina");
    let _rina = Person::with(&app, &platform, "sub-rina", &SELF).await;
    let boss = employee("E-9", "Rina").await;
    link(boss.id, "sub-rina").await;
    reports_to(office.andi_id, boss.id, "2026-12-01").await;

    // Thirty minutes past the tolerance of ten, and not a minute sooner.
    app.travel_to(at(MONDAY, "08:39"));
    app.command("attendance:alert").await.assert_successful();
    let early = told().await;
    assert!(early.is_empty(), "{early:?}");

    app.travel_to(at(MONDAY, "08:40"));
    app.command("attendance:alert").await.assert_successful();
    app.command("attendance:alert").await.assert_successful();

    let notices = told().await;
    let who: Vec<&str> = notices.iter().map(|(sub, _)| sub.as_str()).collect();
    assert_eq!(who, ["sub-budi", "sub-rina"]);
    assert!(notices[1].1.contains("Andi"), "{notices:?}");
}

#[laravel::test(app = create)]
async fn nobody_is_told_who_came_or_has_the_day_off(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    let bela = employee("E-2", "Bela").await;
    let off = json!({ "employee_ids": [bela.id], "from": MONDAY, "to": MONDAY, "weekdays": [1], "shift": "off" });
    office
        .hr
        .post(&app, "/attendance/roster", off)
        .await
        .assert_redirect_back_without_errors();

    app.travel_to(at(MONDAY, "10:00"));
    app.command("attendance:alert").await.assert_successful();

    assert!(told().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_selfie_older_than_90_days_is_removed_and_the_punch_stays(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    let path = punches().await[0].selfie_path.clone().unwrap();

    app.travel_to(at("2027-03-13", "01:00"));
    app.command("attendance:purge-selfies").await.assert_successful();
    disk.assert_exists(&path).await;

    app.travel_to(at("2027-03-15", "01:00"));
    app.command("attendance:purge-selfies").await.assert_successful();

    disk.assert_missing(&path).await;
    let kept = punches().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].selfie_path, None);
    assert!(kept[0].selfie_purged_at.is_some());
    assert_eq!(entries("attendance.selfies_purged").await.len(), 1);
}

#[laravel::test(app = create)]
async fn both_jobs_are_on_the_schedule(app: Application) {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("attendance:alert")
        .assert_output_contains("attendance:purge-selfies");
}
