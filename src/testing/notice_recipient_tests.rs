//! Who is told: everyone who may act on a thing, and nobody who may not.

use laravel::mail;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::access::permission;
use crate::shared::notifications::{self, InAppNotification, Notice};
use crate::testing::fixtures::workforce::{
    Person, SELF, employee, joins, let_out, reports_to, suspends, tenant, told_to, waits_at_most, works_at,
};
use crate::testing::fixtures::{self as common, add_branch, create, platform, sign_in, sso_tenant};

const HR: [&str; 5] = [
    permission::LEAVE_MANAGE,
    permission::OVERTIME_MANAGE,
    permission::SELF_VIEW,
    permission::EMPLOYEES_VIEW,
    permission::EMPLOYEES_UPDATE,
];
const EMPLOYEE: [&str; 2] = [permission::SELF_VIEW, permission::SELF_UPDATE];
const TODAY: &str = "2026-12-14";

/// Monday 14 December 2026.
fn monday(app: &Application) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
}

/// The links of what the account was told, the oldest first.
async fn links_of(sub: &str) -> Vec<String> {
    let sub = sub.to_owned();
    common::in_tenant("maju-jaya", async || {
        InAppNotification::query()
            .filter(InAppNotification::user_sub.eq(sub))
            .order_by(InAppNotification::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter_map(|notice| notice.link)
            .collect()
    })
    .await
}

/// How many of what the account was told say `words`.
async fn heard(sub: &str, words: &str) -> usize {
    told_to(sub)
        .await
        .iter()
        .filter(|(title, _)| title.contains(words))
        .count()
}

async fn marriage_leave(app: &Application, hr: &Person, who: &Person) {
    let kind = hr
        .list(app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Menikah")
        .and_then(|one| one["id"].as_u64())
        .unwrap();
    who.post(
        app,
        "/time-off/requests",
        json!({ "leave_type_id": kind, "starts_on": "2026-12-21", "ends_on": "2026-12-21",
            "reason": "Acara keluarga" }),
    )
    .await
    .assert_redirect_back_without_errors();
}

async fn default_types(app: &Application, hr: &Person) {
    hr.post(app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();
}

fn correction() -> Value {
    json!({ "work_date": TODAY, "clock_in": "08:00", "clock_out": "09:00", "reason": "Lupa absen" })
}

#[laravel::test(app = create)]
async fn an_account_let_out_of_the_company_is_emailed_nothing(app: Application) {
    monday(&app);
    let mail = mail::fake();
    let platform = platform();
    let _fake = platform.serve();
    Person::with(&app, &platform, "sub-budi", &SELF).await;
    common::in_tenant("maju-jaya", async || {
        let notice = Notice {
            key: "approval:1:1",
            title: "Menunggu persetujuan Anda: Cuti Sari",
            link: Some("/approvals"),
        };
        notifications::deliver(&tenant().await, "sub-budi", &notice)
            .await
            .unwrap();
    })
    .await;
    let_out("sub-budi").await;

    app.command("notifications:email").await.assert_successful();

    mail.assert_nothing_sent();
}

#[laravel::test(app = create)]
async fn a_manager_let_out_of_the_company_is_passed_over(app: Application) {
    monday(&app);
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    joins(&platform, "sub-andi", "Andi Pratama");
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    Person::with(&app, &platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    default_types(&app, &hr).await;
    let_out("sub-andi").await;

    marriage_leave(&app, &hr, &budi).await;

    assert_eq!(heard("sub-andi", "Menunggu persetujuan Anda").await, 0);
    assert_eq!(heard("sub-sari", "Menunggu persetujuan Anda").await, 1);
}

#[laravel::test(app = create)]
async fn a_stopped_manager_is_passed_over_for_a_correction(app: Application) {
    monday(&app);
    let platform = platform();
    joins(&platform, "sub-andi", "Andi Pratama");
    let _fake = platform.serve();
    let _hr = Person::with(
        &app,
        &platform,
        "sub-sari",
        &[permission::SELF_VIEW, permission::ATTENDANCE_APPROVE],
    )
    .await;
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    Person::with(&app, &platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi_id = employee("E-2", "Andi Pratama", "2020-01-06", Some("sub-andi")).await;
    reports_to(budi_id, andi_id).await;
    suspends("sub-andi").await;

    budi.post(&app, "/attendance/corrections", correction())
        .await
        .assert_redirect()
        .assert_session_missing("errors");

    assert_eq!(heard("sub-andi", "koreksi").await, 0);
    assert_eq!(heard("sub-sari", "koreksi").await, 1);
}

#[laravel::test(app = create)]
async fn hr_of_a_branch_is_told_what_waits_from_that_branch_alone(app: Application) {
    monday(&app);
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    for (sub, name) in [("sub-hana", "Hana"), ("sub-timur", "Tono Timur")] {
        joins(&platform, sub, name);
    }
    let _fake = platform.serve();
    let west = add_branch("maju-jaya", "MAJU", "Cabang Barat", false);
    let east = add_branch("maju-jaya", "MAJU", "Cabang Timur", false);
    let mut everything = permission::ALL.to_vec();
    let boss = Person::with(&app, &platform, "sub-sari", &everything).await;
    everything.retain(|one| *one != permission::PERMISSIONS_MANAGE);
    Person::with(&app, &platform, "sub-hana", &everything).await;
    let budi = Person::with(&app, &platform, "sub-budi", &EMPLOYEE).await;
    let tono = Person::with(&app, &platform, "sub-timur", &EMPLOYEE).await;
    let budi_id = employee("E-1", "Budi Barat", "2024-03-01", Some("sub-budi")).await;
    works_at(budi_id, west).await;
    let tono_id = employee("E-2", "Tono Timur", "2024-03-01", Some("sub-timur")).await;
    works_at(tono_id, east).await;
    let hana_id = employee("E-3", "Hana Barat", "2024-03-01", Some("sub-hana")).await;
    works_at(hana_id, west).await;
    let user = crate::shared::auth::User::first_where(crate::shared::auth::User::sub.eq("sub-hana"))
        .await
        .unwrap()
        .unwrap();
    boss.put(
        &app,
        &format!("/people/{}/branches", user.id),
        json!({ "branch_ids": [west] }),
    )
    .await
    .assert_redirect_back_without_errors();
    default_types(&app, &boss).await;

    for (who, gender) in [(&budi, "male"), (&tono, "female")] {
        marriage_leave(&app, &boss, who).await;
        who.post(&app, "/attendance/corrections", correction())
            .await
            .assert_redirect()
            .assert_session_missing("errors");
        who.post(&app, "/profile/changes", json!({ "gender": gender }))
            .await
            .assert_redirect();
    }

    for words in ["Menikah Budi", "Budi Barat mengajukan koreksi", "Perubahan data Budi"] {
        assert_eq!(heard("sub-hana", words).await, 1, "{words}");
    }
    assert_eq!(heard("sub-hana", "Tono").await, 0);
    assert_eq!(heard("sub-sari", "Tono").await, 3);
}

#[laravel::test(app = create)]
async fn a_platform_admin_is_told_what_nobody_can_decide(app: Application) {
    monday(&app);
    let platform = platform();
    platform
        .person("sub-rina", "Rina Admin", "sub-rina@example.test")
        .grant("sub-rina", vec![sso_tenant("maju-jaya", "admin")]);
    let _fake = platform.serve();
    let rina = sign_in(&app, &platform, "sub-rina").await;
    app.get("/dashboard").with_cookies_from(&rina).await.assert_ok();
    let budi = Person::with(&app, &platform, "sub-budi", &EMPLOYEE).await;
    employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;

    budi.post(&app, "/profile/changes", json!({ "gender": "male" }))
        .await
        .assert_redirect();

    assert_eq!(heard("sub-rina", "Belum ada yang bisa memutuskan").await, 1);
    // Where permissions are given, which is what is asked of them.
    assert_eq!(links_of("sub-rina").await, ["/people"]);
}

#[laravel::test(app = create)]
async fn what_nobody_can_decide_reaches_whoever_manages_access(app: Application) {
    monday(&app);
    let platform = platform();
    let _fake = platform.serve();
    let sari = Person::with(
        &app,
        &platform,
        "sub-sari",
        &[permission::SELF_VIEW, permission::PERMISSIONS_MANAGE],
    )
    .await;
    let budi = Person::with(
        &app,
        &platform,
        "sub-budi",
        &[
            permission::SELF_VIEW,
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_UPDATE,
        ],
    )
    .await;
    employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    let andi = employee("E-2", "Andi Pratama", "2020-01-06", None).await;
    let _ = &sari;

    // No manager, and nobody approves attendance.
    budi.post(&app, "/attendance/corrections", correction())
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    // Only who asks may change records.
    budi.post(
        &app,
        &format!("/employees/{andi}/employment-changes"),
        json!({ "movement": "promotion", "employment_type": "permanent", "position": "Manajer",
            "effective_date": TODAY, "reason": "Promosi tahunan" }),
    )
    .await
    .assert_redirect();

    assert_eq!(heard("sub-sari", "Belum ada yang bisa memutuskan").await, 2);
    assert_eq!(links_of("sub-sari").await, ["/people", "/people"]);
}

#[laravel::test(app = create)]
async fn an_employee_is_told_when_hr_voids_what_was_approved(app: Application) {
    monday(&app);
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    default_types(&app, &hr).await;
    marriage_leave(&app, &hr, &budi).await;
    budi.post(
        &app,
        "/overtime/requests",
        json!({ "work_date": TODAY, "starts": "18:00", "ends": "19:00", "reason": "Tutup buku" }),
    )
    .await
    .assert_redirect_back_without_errors();
    for waiting in hr.list(&app, "/approvals", "waiting").await {
        hr.put(
            &app,
            waiting["decide_url"].as_str().unwrap(),
            json!({ "approved": true, "level": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();
    }
    let leave = budi.list(&app, "/time-off", "requests").await[0]["id"].clone();
    let overtime = budi.list(&app, "/overtime", "requests").await[0]["id"].clone();

    for path in [
        format!("/time-off/requests/{leave}"),
        format!("/overtime/requests/{overtime}"),
    ] {
        hr.delete(&app, &path).await.assert_redirect_back_without_errors();
    }

    assert_eq!(heard("sub-budi", "dibatalkan oleh HR").await, 2);
}

#[laravel::test(app = create)]
async fn whoever_proposed_a_change_is_told_how_it_was_decided(app: Application) {
    monday(&app);
    let platform = platform();
    joins(&platform, "sub-andi", "Andi Pratama");
    let _fake = platform.serve();
    let sari = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = Person::with(&app, &platform, "sub-andi", &HR).await;
    let budi_id = employee("E-1", "Budi Santoso", "2024-03-01", None).await;
    let boss = employee("E-2", "Dewi Anggraini", "2020-01-06", None).await;

    sari.post(
        &app,
        &format!("/employees/{budi_id}/employment-changes"),
        json!({ "movement": "promotion", "employment_type": "permanent", "position": "Manajer",
            "effective_date": TODAY, "reason": "Promosi tahunan" }),
    )
    .await
    .assert_redirect();
    sari.post(
        &app,
        "/organization/reporting-lines",
        json!({ "employee_id": budi_id, "manager_id": boss, "kind": "primary",
            "effective_from": TODAY, "reason": "Struktur baru" }),
    )
    .await
    .assert_redirect();
    let change = andi.list(&app, "/employment-approvals", "changes").await[0]["change"]["id"].clone();
    let line = andi.list(&app, "/employment-approvals", "lines").await[0]["id"].clone();
    andi.put(
        &app,
        &format!("/employment-approvals/{change}"),
        json!({ "decision": "approve" }),
    )
    .await
    .assert_redirect();
    andi.put(
        &app,
        &format!("/organization/reporting-line-decisions/{line}"),
        json!({ "decision": "reject", "note": "Belum waktunya" }),
    )
    .await
    .assert_redirect();

    assert_eq!(heard("sub-sari", "disetujui").await, 1);
    assert_eq!(heard("sub-sari", "ditolak: Belum waktunya").await, 1);
    assert_eq!(heard("sub-andi", "disetujui").await, 0);
}

#[laravel::test(app = create)]
async fn a_reminder_goes_to_whoever_may_decide_now(app: Application) {
    monday(&app);
    let platform = platform();
    joins(&platform, "sub-andi", "Andi Pratama");
    let _fake = platform.serve();
    let approve = [permission::SELF_VIEW, permission::ATTENDANCE_APPROVE];
    Person::with(&app, &platform, "sub-sari", &approve).await;
    let budi = Person::with(&app, &platform, "sub-budi", &SELF).await;
    employee("E-1", "Budi Santoso", "2024-03-01", Some("sub-budi")).await;
    waits_at_most("correction", 1).await;
    budi.post(&app, "/attendance/corrections", correction())
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    // The job passes from Sari to Andi.
    Person::with(&app, &platform, "sub-sari", &SELF).await;
    Person::with(&app, &platform, "sub-andi", &approve).await;
    app.travel_to("2026-12-14T03:10:00Z".parse::<Timestamp>().unwrap());

    app.command("attendance:chase").await.assert_successful();

    assert_eq!(heard("sub-sari", "Lewat batas waktu").await, 0);
    assert_eq!(heard("sub-andi", "Lewat batas waktu").await, 1);
    assert_eq!(heard("sub-andi", "Budi Santoso mengajukan").await, 2);
}
