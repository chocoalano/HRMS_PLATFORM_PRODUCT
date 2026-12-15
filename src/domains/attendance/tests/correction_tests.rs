//! Putting a day right, and looking at what was flagged.

use laravel::http::client::Attachment;
use laravel::storage::{self, FakeDisk};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::clock_tests::{ELSEWHERE, OFFICE, here, morning, office, prop, punches, roster_today, send, today};
use super::common::{HR, MONDAY, Person, SELF, at, employee, entries, events, joins, link, reports_to};
use super::roster_tests::shift;
use crate::shared::notifications::InAppNotification;
use crate::testing::fixtures::workforce::{told_to, waits_at_most};
use crate::testing::fixtures::{create, platform};

fn files() -> FakeDisk {
    storage::fake("local").unwrap()
}

fn fix(clock_in: &str, clock_out: &str) -> Value {
    json!({ "work_date": MONDAY, "clock_in": clock_in, "clock_out": clock_out, "reason": "Lupa absen" })
}

async fn waiting(app: &Application, who: &Person, kind: &str) -> Vec<Value> {
    who.get(app, "/attendance/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .prop(kind)
        .and_then(Value::as_array)
        .cloned()
        .unwrap()
}

fn id_of(items: &[Value]) -> u64 {
    items[0]["id"].as_u64().unwrap()
}

#[laravel::test(app = create)]
async fn an_approved_correction_becomes_the_time_used_and_keeps_the_punches(app: Application) {
    app.travel_to(at(MONDAY, "08:30"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    app.travel_to(at(MONDAY, "18:00"));
    office.andi.again(&app, &platform).await;
    office.hr.again(&app, &platform).await;

    office
        .andi
        .post(&app, "/attendance/corrections", fix("08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();
    // Only one may wait for a day at a time.
    office
        .andi
        .post(&app, "/attendance/corrections", fix("07:00", "17:00"))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);
    let id = id_of(&waiting(&app, &office.hr, "corrections").await);
    office
        .hr
        .put(
            &app,
            &format!("/attendance/corrections/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();

    let session = &today(&app, &office.andi).await[0];
    assert_eq!(session["clock_in"], "08:00");
    assert_eq!(session["clock_out"], "17:00");
    assert_eq!(session["status"], "present");
    assert_eq!(session["late_minutes"], 0);
    let kept = punches().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].received_at, at(MONDAY, "08:30"));
    assert_eq!(events("hrms.attendance.correction_approved.v1").await.len(), 1);
    assert!(waiting(&app, &office.hr, "corrections").await.is_empty());
}

#[laravel::test(app = create)]
async fn the_first_approver_of_the_route_may_decide(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    joins(&platform, "sub-cici", "Cici");
    joins(&platform, "sub-rina", "Rina");
    let cici = Person::with(&app, &platform, "sub-cici", &SELF).await;
    let boss_account = Person::with(&app, &platform, "sub-rina", &SELF).await;
    let boss = employee("E-9", "Rina").await;
    link(boss.id, "sub-rina").await;
    reports_to(office.andi_id, boss.id, "2026-12-01").await;
    office
        .andi
        .post(&app, "/attendance/corrections", fix("08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();
    let id = id_of(&waiting(&app, &boss_account, "corrections").await);
    let path = format!("/attendance/corrections/{id}");

    assert!(waiting(&app, &cici, "corrections").await.is_empty());
    cici.put(&app, &path, json!({ "approved": true }))
        .await
        .assert_forbidden();
    boss_account
        .put(&app, &path, json!({ "approved": false, "note": "Jam tidak sesuai" }))
        .await
        .assert_redirect_back_without_errors();

    let mine = prop(&app, &office.andi, "corrections").await;
    assert_eq!(mine[0]["status"], "rejected");
    assert_eq!(mine[0]["note"], "Jam tidak sesuai");
    // Decided once.
    boss_account
        .put(&app, &path, json!({ "approved": true }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
}

#[laravel::test(app = create)]
async fn nobody_decides_their_own(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let sari = employee("E-7", "Sari").await;
    link(sari.id, "sub-sari").await;
    let both = Person::with(&app, &platform, "sub-budi", &[HR[0], HR[2], SELF[0]]).await;
    let budi = employee("E-8", "Budi").await;
    link(budi.id, "sub-budi").await;
    both.post(&app, "/attendance/corrections", fix("08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();
    let id = id_of(&waiting(&app, &hr, "corrections").await);

    assert!(waiting(&app, &both, "corrections").await.is_empty());
    both.put(
        &app,
        &format!("/attendance/corrections/{id}"),
        json!({ "approved": true }),
    )
    .await
    .assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_correction_older_than_31_days_is_refused(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    let on = |day: &str| json!({ "work_date": day, "clock_in": "08:00", "reason": "Lupa absen" });

    office
        .andi
        .post(&app, "/attendance/corrections", on("2026-11-12"))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);
    office
        .andi
        .post(&app, "/attendance/corrections", on("2026-12-15"))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);
    office
        .andi
        .post(
            &app,
            "/attendance/corrections",
            json!({ "work_date": MONDAY, "reason": "Lupa" }),
        )
        .await
        .assert_redirect_back_with_errors(&["clock_in"]);
    office
        .andi
        .post(&app, "/attendance/corrections", on("2026-11-13"))
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn a_night_without_any_punch_is_put_right_across_midnight(app: Application) {
    app.travel_to(at(MONDAY, "07:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    let night = json!({ "code": "MALAM", "name": "Malam", "starts": "22:00", "ends": "06:00",
        "break_minutes": 60, "tolerance_minutes": 10 });
    roster_today(&app, &office, night).await;
    app.travel_to(at("2026-12-15", "09:00"));
    office.andi.again(&app, &platform).await;
    office.hr.again(&app, &platform).await;
    office
        .andi
        .post(&app, "/attendance/corrections", fix("22:00", "06:00"))
        .await
        .assert_redirect_back_without_errors();
    let id = id_of(&waiting(&app, &office.hr, "corrections").await);
    office
        .hr
        .put(
            &app,
            &format!("/attendance/corrections/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();

    let history = prop(&app, &office.andi, "history").await;
    let session = &history.as_array().unwrap()[0];
    assert_eq!(session["date"], MONDAY);
    assert_eq!(session["status"], "present");
    assert_eq!(session["late_minutes"], 0);
    assert_eq!(session["early_minutes"], 0);
}

#[laravel::test(app = create)]
async fn nobody_reviews_their_own_punch(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    let mut body = here(ELSEWHERE, "k1");
    body["reason"] = json!("Menemui pelanggan");
    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_without_errors();
    let id = id_of(&waiting(&app, &office.hr, "punches").await);
    // Andi may now decide for everyone, and still not for himself.
    let andi = Person::with(&app, &platform, "sub-budi", &[HR[2], SELF[0]]).await;

    assert!(waiting(&app, &andi, "punches").await.is_empty());
    andi.put(
        &app,
        &format!("/attendance/punch-reviews/{id}"),
        json!({ "approved": true }),
    )
    .await
    .assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_reviewed_punch_no_longer_waits_for_anyone(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    let mut body = here(ELSEWHERE, "k1");
    body["reason"] = json!("Menemui pelanggan");
    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_without_errors();
    assert!(told_to("sub-sari").await.iter().any(|(_, dealt)| !*dealt));
    let id = id_of(&waiting(&app, &office.hr, "punches").await);

    office
        .hr
        .put(
            &app,
            &format!("/attendance/punch-reviews/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();

    assert!(told_to("sub-sari").await.iter().all(|(_, dealt)| *dealt));
}

#[laravel::test(app = create)]
async fn a_split_day_asks_which_shift_and_fixes_that_one(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    let part = |code: &str, name: &str, starts: &str, ends: &str| {
        json!({ "code": code, "name": name, "starts": starts, "ends": ends,
            "break_minutes": 0, "tolerance_minutes": 10 })
    };
    for body in [
        part("PAGI", "Pagi", "08:00", "12:00"),
        part("SIANG", "Siang", "13:00", "17:00"),
    ] {
        let shift = shift(&app, &office.hr, body).await;
        let day = json!({ "employee_ids": [office.andi_id], "from": MONDAY, "to": MONDAY, "weekdays": [1],
            "shift": shift.to_string(), "split": true });
        office.hr.post(&app, "/attendance/roster", day).await.assert_redirect();
    }
    for (time, direction, key) in [("08:00", "in", "k1"), ("12:00", "out", "k2"), ("13:00", "in", "k3")] {
        app.travel_to(at(MONDAY, time));
        office.andi.again(&app, &platform).await;
        send(&app, &office.andi, direction, here(OFFICE, key))
            .await
            .assert_redirect_back_without_errors();
    }
    app.travel_to(at(MONDAY, "18:00"));
    office.andi.again(&app, &platform).await;
    office.hr.again(&app, &platform).await;
    let mut asked = json!({ "work_date": MONDAY, "clock_out": "17:00", "reason": "Lupa absen pulang" });

    office
        .andi
        .post(&app, "/attendance/corrections", asked.clone())
        .await
        .assert_redirect_back_with_errors(&["entry_id"]);
    let choices = prop(&app, &office.andi, "shifts").await;
    let afternoon = choices
        .as_array()
        .and_then(|all| all.iter().find(|one| one["label"] == "Siang 13:00–17:00"))
        .expect("the afternoon shift to choose");
    asked["entry_id"] = afternoon["id"].clone();
    office
        .andi
        .post(&app, "/attendance/corrections", asked)
        .await
        .assert_redirect_back_without_errors();
    let queued = waiting(&app, &office.hr, "corrections").await;
    assert_eq!(queued[0]["shift"], "Siang 13:00–17:00");
    office
        .hr
        .put(
            &app,
            &format!("/attendance/corrections/{}", id_of(&queued)),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();

    let sessions = today(&app, &office.andi).await;
    assert_eq!(sessions[0]["clock_out"], "12:00");
    assert_eq!(sessions[0]["status"], "present");
    assert_eq!(sessions[1]["clock_out"], "17:00");
    assert_eq!(sessions[1]["status"], "present");
}

#[laravel::test(app = create)]
async fn a_waiting_correction_is_shown_on_the_clock_of_the_persons_site(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    // Sorts before the office, is two hours ahead, and nobody is assigned to it.
    let far = json!({ "name": "Ambon", "latitude": -3.6954, "longitude": 128.1814, "radius_m": 100,
        "zone": "wit" });
    office.hr.post(&app, "/attendance/sites", far).await.assert_redirect();
    office
        .andi
        .post(&app, "/attendance/corrections", fix("08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();

    let queued = waiting(&app, &office.hr, "corrections").await;

    assert_eq!(queued[0]["clock_in"], "08:00");
    assert_eq!(queued[0]["clock_out"], "17:00");
}

#[laravel::test(app = create)]
async fn leaving_after_midnight_goes_on_the_next_day(app: Application) {
    app.travel_to(at(MONDAY, "08:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    app.travel_to(at("2026-12-15", "09:00"));
    office.andi.again(&app, &platform).await;
    office.hr.again(&app, &platform).await;
    let asked =
        |clock_out: &str| json!({ "work_date": MONDAY, "clock_in": "", "clock_out": clock_out, "reason": "Lembur" });

    // An hour before arriving is a slip of the finger, not a day later.
    office
        .andi
        .post(&app, "/attendance/corrections", asked("07:00"))
        .await
        .assert_redirect_back_with_errors(&["clock_out"]);
    office
        .andi
        .post(&app, "/attendance/corrections", asked("01:00"))
        .await
        .assert_redirect_back_without_errors();
    let id = id_of(&waiting(&app, &office.hr, "corrections").await);
    office
        .hr
        .put(
            &app,
            &format!("/attendance/corrections/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();

    let history = prop(&app, &office.andi, "history").await;
    let monday = history
        .as_array()
        .and_then(|all| all.iter().find(|one| one["date"] == MONDAY))
        .expect("Monday's session");
    assert_eq!(monday["clock_out"], "01:00");
    assert_eq!(monday["status"], "present");
    assert_eq!(monday["early_minutes"], 0);
}

#[laravel::test(app = create)]
async fn a_rejected_review_leaves_the_day_absent(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let mut office = office(&app, &platform, false).await;
    roster_today(&app, &office, morning()).await;
    let mut body = here(ELSEWHERE, "k1");
    body["reason"] = json!("Menemui pelanggan");
    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_without_errors();
    let flagged = waiting(&app, &office.hr, "punches").await;
    assert_eq!(flagged[0]["reason"], "Menemui pelanggan");

    office
        .hr
        .put(
            &app,
            &format!("/attendance/punch-reviews/{}", id_of(&flagged)),
            json!({ "approved": false, "note": "Bukan lokasi kerja" }),
        )
        .await
        .assert_redirect_back_without_errors();

    app.travel_to(at(MONDAY, "18:00"));
    office.andi.again(&app, &platform).await;
    let session = &today(&app, &office.andi).await[0];
    assert_eq!(session["status"], "absent");
    assert_eq!(session["clock_in"], Value::Null);
    assert_eq!(entries("attendance.punch_rejected").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_waiting_correction_can_be_taken_back(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    office
        .andi
        .post(&app, "/attendance/corrections", fix("08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();
    let id = prop(&app, &office.andi, "corrections").await[0]["id"].as_u64().unwrap();

    office
        .andi
        .delete(&app, &format!("/attendance/corrections/{id}"))
        .await
        .assert_redirect_back_without_errors();

    assert!(waiting(&app, &office.hr, "corrections").await.is_empty());
    assert_eq!(prop(&app, &office.andi, "corrections").await[0]["status"], "withdrawn");
}

#[laravel::test(app = create)]
async fn a_selfie_is_shown_only_to_its_owner_and_reviewers_and_audited(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    joins(&platform, "sub-cici", "Cici");
    let cici = Person::with(&app, &platform, "sub-cici", &SELF).await;
    send(&app, &office.andi, "in", here(OFFICE, "k1"))
        .await
        .assert_redirect_back_without_errors();
    let path = format!("/attendance/punches/{}/selfie", punches().await[0].id);

    let own = office.andi.get(&app, &path).await;
    own.assert_ok().assert_header("content-type", "image/jpeg");
    assert!(own.text().contains("JFIF"));
    office.hr.get(&app, &path).await.assert_ok();
    cici.get(&app, &path).await.assert_not_found();

    assert_eq!(entries("attendance.selfie_viewed").await.len(), 2);
}

#[laravel::test(app = create)]
async fn evidence_comes_with_a_correction_and_is_read_by_the_reviewer(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    let pdf: &[u8] = b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\n%%EOF\n";

    office
        .andi
        .upload(
            &app,
            "/attendance/corrections",
            fix("08:00", "17:00"),
            "evidence",
            Attachment::from_data(pdf.to_vec(), "surat tugas.pdf"),
        )
        .await
        .assert_redirect_back_without_errors();

    let id = id_of(&waiting(&app, &office.hr, "corrections").await);
    let shown = office
        .hr
        .get(&app, &format!("/attendance/corrections/{id}/evidence"))
        .await;
    shown.assert_ok();
    assert_eq!(shown.text().as_bytes(), pdf);
    assert_eq!(entries("attendance.evidence_viewed").await.len(), 1);
    drop(disk);
}

#[laravel::test(app = create)]
async fn a_rejection_says_why_and_both_sides_are_told(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    joins(&platform, "sub-rina", "Rina");
    let boss_account = Person::with(&app, &platform, "sub-rina", &SELF).await;
    let boss = employee("E-9", "Rina").await;
    link(boss.id, "sub-rina").await;
    reports_to(office.andi_id, boss.id, "2026-12-01").await;

    office
        .andi
        .post(&app, "/attendance/corrections", fix("08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();
    let asked = bell("sub-rina").await;
    assert!(asked.iter().any(|title| title.contains("koreksi absensi")), "{asked:?}");

    let id = id_of(&waiting(&app, &boss_account, "corrections").await);
    let path = format!("/attendance/corrections/{id}");
    boss_account
        .put(&app, &path, json!({ "approved": false }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    boss_account
        .put(&app, &path, json!({ "approved": false, "note": "Jam tidak sesuai" }))
        .await
        .assert_redirect_back_without_errors();

    let told = bell("sub-budi").await;
    assert!(told.iter().any(|title| title.contains("ditolak")), "{told:?}");
}

/// What the bell of this account says.
async fn bell(sub: &str) -> Vec<String> {
    let sub = sub.to_owned();
    crate::testing::fixtures::in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub.as_str()))
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.title)
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_correction_left_too_long_is_brought_up_again_until_it_is_decided(app: Application) {
    app.travel_to(at(MONDAY, "18:00"));
    let _disk = files();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;
    waits_at_most("correction", 1).await;
    office
        .andi
        .post(&app, "/attendance/corrections", fix("08:00", "17:00"))
        .await
        .assert_redirect_back_without_errors();
    let id = id_of(&waiting(&app, &office.hr, "corrections").await);

    app.travel_to(at(MONDAY, "19:05"));
    app.command("attendance:chase").await.assert_successful();
    let titles = told_to("sub-sari").await;
    assert_eq!(
        titles
            .iter()
            .filter(|(title, _)| title.starts_with("Lewat batas waktu:"))
            .count(),
        1,
        "{titles:?}"
    );

    office
        .hr
        .put(
            &app,
            &format!("/attendance/corrections/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert!(told_to("sub-sari").await.iter().all(|(_, dealt)| *dealt));
}
