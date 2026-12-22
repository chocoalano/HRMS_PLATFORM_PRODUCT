//! A locked period takes nothing more that would change its pay, and says so.

use laravel::testing::prelude::*;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use super::common::{Bridge, PERIOD, bridge, user};
use crate::domains::payroll::{
    CutoffRepository as _, CutoffState, PayrollRefusal, Ports as _, bridge_export, ports, run_cutoff, run_payroll,
};
use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, joins, punched};
use crate::testing::fixtures::{create, platform};

const KEEPER: [&str; 3] = [
    permission::OVERTIME_MANAGE,
    permission::LEAVE_MANAGE,
    permission::SELF_VIEW,
];

async fn keeper(app: &Application, platform: &FakePlatform) -> Person {
    joins(platform, "sub-hana", "Hana Putri");

    Person::with(app, platform, "sub-hana", &KEEPER).await
}

async fn unpaid_type(app: &Application, hr: &Person) -> u64 {
    hr.post(app, "/time-off/default-types", json!({}))
        .await
        .assert_redirect_back_without_errors();

    hr.list(app, "/time-off/admin", "types")
        .await
        .iter()
        .find(|one| one["name"] == "Cuti tanpa upah")
        .and_then(|one| one["id"].as_u64())
        .expect("the unpaid type")
}

fn overtime(work_date: &str, starts: &str, ends: &str) -> serde_json::Value {
    json!({ "work_date": work_date, "starts": starts, "ends": ends, "reason": "Tutup buku" })
}

fn leave(leave_type_id: u64, day: &str) -> serde_json::Value {
    json!({ "leave_type_id": leave_type_id, "starts_on": day, "ends_on": day, "reason": "Urusan keluarga" })
}

async fn agrees(app: &Application, office: &Bridge) {
    for waiting in office.andi.list(app, "/approvals", "waiting").await {
        let decide = waiting["decide_url"].as_str().unwrap().to_owned();
        office
            .andi
            .put(app, &decide, json!({ "approved": true, "level": 1 }))
            .await
            .assert_redirect_back_without_errors();
    }
}

async fn lock_december(office: &Bridge) {
    office
        .within(async || {
            let (sari, fina) = (user("sub-sari").await, user("sub-fina").await);
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
        })
        .await;
}

async fn worked_late(office: &Bridge) {
    punched(
        office.budi_id,
        "2026-12-14",
        "2026-12-14T01:00:00Z",
        "2026-12-14T13:00:00Z",
    )
    .await;
}

#[laravel::test(app = create)]
async fn a_locked_period_takes_no_overtime_and_no_leave_without_pay(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let unpaid = unpaid_type(&app, &office.hr).await;
    lock_december(&office).await;

    office
        .budi
        .post(&app, "/overtime/requests", overtime("2026-12-14", "17:00", "19:00"))
        .await
        .assert_redirect_back_with_errors(&["work_date"]);
    office
        .budi
        .post(&app, "/time-off/requests", leave(unpaid, "2026-12-15"))
        .await
        .assert_redirect_back_with_errors(&["starts_on"]);
    assert!(office.budi.list(&app, "/overtime", "requests").await.is_empty());
    assert!(office.budi.list(&app, "/time-off", "requests").await.is_empty());

    // The next period is open.
    office
        .budi
        .post(&app, "/time-off/requests", leave(unpaid, "2027-01-04"))
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn what_a_locked_period_paid_or_took_is_not_voided(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let keeper = keeper(&app, &platform).await;
    let unpaid = unpaid_type(&app, &office.hr).await;
    worked_late(&office).await;
    office
        .budi
        .post(&app, "/overtime/requests", overtime("2026-12-14", "17:00", "19:00"))
        .await
        .assert_redirect_back_without_errors();
    office
        .budi
        .post(&app, "/time-off/requests", leave(unpaid, "2026-12-15"))
        .await
        .assert_redirect_back_without_errors();
    agrees(&app, &office).await;
    lock_december(&office).await;

    let worked = office.budi.list(&app, "/overtime", "requests").await[0]["id"]
        .as_u64()
        .unwrap();
    let away = office.budi.list(&app, "/time-off", "requests").await[0]["id"]
        .as_u64()
        .unwrap();
    keeper
        .delete(&app, &format!("/overtime/requests/{worked}"))
        .await
        .assert_redirect_back_with_errors(&["request"]);
    keeper
        .delete(&app, &format!("/time-off/requests/{away}"))
        .await
        .assert_redirect_back_with_errors(&["request"]);
    assert_eq!(
        office.budi.list(&app, "/overtime", "requests").await[0]["status"],
        "approved"
    );
    assert_eq!(
        office.budi.list(&app, "/time-off", "requests").await[0]["status"],
        "approved"
    );
}

#[laravel::test(app = create)]
async fn what_still_waits_when_a_period_is_fixed_may_only_be_rejected(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let unpaid = unpaid_type(&app, &office.hr).await;
    worked_late(&office).await;
    office
        .budi
        .post(&app, "/overtime/requests", overtime("2026-12-14", "17:00", "19:00"))
        .await
        .assert_redirect_back_without_errors();
    office
        .budi
        .post(&app, "/time-off/requests", leave(unpaid, "2026-12-15"))
        .await
        .assert_redirect_back_without_errors();
    // A lock refuses what waits, so this stands for one that lands between the asking and the yes.
    office
        .within(async || {
            let from = "2026-12-01".parse().unwrap();
            let to = "2026-12-31".parse().unwrap();
            let mut cutoff = ports()
                .cutoffs()
                .add_cutoff(office.scope(), PERIOD, from, to, "sub-sari")
                .await
                .unwrap();
            cutoff.state = CutoffState::Locked;
            ports().cutoffs().save_cutoff(office.scope(), &cutoff).await.unwrap();
        })
        .await;

    for waiting in office.andi.list(&app, "/approvals", "waiting").await {
        let decide = waiting["decide_url"].as_str().unwrap().to_owned();
        office
            .andi
            .put(&app, &decide, json!({ "approved": true, "level": 1 }))
            .await
            .assert_redirect_back_with_errors(&["decision"]);
        office
            .andi
            .put(
                &app,
                &decide,
                json!({ "approved": false, "level": 1, "note": "Periode sudah dikunci" }),
            )
            .await
            .assert_redirect_back_without_errors();
    }
    assert_eq!(
        office.budi.list(&app, "/overtime", "requests").await[0]["status"],
        "rejected"
    );
    assert_eq!(
        office.budi.list(&app, "/time-off", "requests").await[0]["status"],
        "rejected"
    );
}

#[laravel::test(app = create)]
async fn a_period_that_has_not_ended_says_what_locking_it_closes(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .within(async || {
            let said = async |month: &str| {
                run_cutoff::readiness(&ports(), office.scope(), month)
                    .await
                    .unwrap()
                    .unwrap()
                    .warnings
                    .iter()
                    .any(|one| one.contains("baru berakhir"))
            };
            assert!(said(PERIOD).await);
            assert!(!said("2026-11").await);
        })
        .await;
}

async fn days_of(office: &Bridge, month: &str) -> (String, String) {
    let (from, to) = run_cutoff::window(&ports(), office.scope(), month)
        .await
        .unwrap()
        .unwrap();

    (from.to_string(), to.to_string())
}

async fn cut_off_on(office: &Bridge, day: Option<u8>) {
    let sari = user("sub-sari").await;
    run_payroll::save_cutoff(&ports(), &office.tenant, &sari, day)
        .await
        .unwrap()
        .unwrap();
}

#[laravel::test(app = create)]
async fn a_new_cut_off_day_neither_counts_a_day_twice_nor_skips_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    lock_december(&office).await;

    office
        .within(async || {
            cut_off_on(&office, Some(20)).await;
            // December keeps the days it was locked with, and January starts the day after them.
            assert_eq!(
                days_of(&office, PERIOD).await,
                ("2026-12-01".to_owned(), "2026-12-31".to_owned())
            );
            assert_eq!(
                days_of(&office, "2027-01").await,
                ("2027-01-01".to_owned(), "2027-01-20".to_owned())
            );
            let january = run_payroll::simulate(&ports(), office.scope(), "2027-01")
                .await
                .unwrap()
                .unwrap();
            assert_eq!(january.from.to_string(), "2027-01-01");
            let seen = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(seen.from.to_string(), "2026-12-01");
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_later_cut_off_day_leaves_no_day_out_and_a_draft_made_before_it_is_stale(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office.within(async || cut_off_on(&office, Some(20)).await).await;
    lock_december(&office).await;

    office
        .within(async || {
            cut_off_on(&office, None).await;
            assert_eq!(
                days_of(&office, "2027-01").await,
                ("2026-12-21".to_owned(), "2027-01-31".to_owned())
            );

            let (sari, fina) = (user("sub-sari").await, user("sub-fina").await);
            run_cutoff::prepare(&ports(), &office.tenant, &sari, "2027-01")
                .await
                .unwrap()
                .unwrap();
            cut_off_on(&office, Some(25)).await;
            assert_eq!(
                run_cutoff::lock(&ports(), &office.tenant, &fina, "2027-01")
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::Stale
            );
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_later_period_is_not_locked_while_an_earlier_one_is_open_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .within(async || {
            let (sari, fina) = (user("sub-sari").await, user("sub-fina").await);
            for month in ["2026-10", "2026-11"] {
                run_cutoff::prepare(&ports(), &office.tenant, &sari, month)
                    .await
                    .unwrap()
                    .unwrap();
                run_cutoff::lock(&ports(), &office.tenant, &fina, month)
                    .await
                    .unwrap()
                    .unwrap();
            }
            bridge_export::reopen(&ports(), &office.tenant, &fina, "2026-10", "Salah hitung")
                .await
                .unwrap()
                .unwrap();
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();

            let blockers = run_cutoff::readiness(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap()
                .blockers;
            assert!(blockers.iter().any(|one| one.contains("2026-10")), "{blockers:?}");
            assert_eq!(
                run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::Blocked
            );
        })
        .await;
}
