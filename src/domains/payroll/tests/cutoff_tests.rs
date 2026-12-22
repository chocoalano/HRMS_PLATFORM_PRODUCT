//! A period previewed, checked, and locked.

use laravel::testing::prelude::*;
use serde_json::json;

use super::common::{PERIOD, amounts, bridge, bridge_at, user};
use crate::domains::cash_advance::{InstallmentStatus, request_cash_advance};
use crate::domains::payroll::{
    CutoffRepository as _, CutoffState, ExceptionKind, ExceptionStatus, PayrollRefusal, Ports as _, SnapshotState,
    ports, run_cutoff,
};
use crate::domains::reimbursement::{ClaimStatus, request_reimbursement};
use crate::testing::fixtures::{create, platform};

#[laravel::test(app = create)]
async fn a_preview_composes_every_amount_with_where_it_came_from(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .within(async || {
            let sari = user("sub-sari").await;
            let cutoff = run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!((cutoff.state, cutoff.version), (CutoffState::Preview, 1));

            let seen = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                amounts(&seen.lines),
                vec![
                    ("Andi Pratama".to_owned(), "base_pay", 7_000_000),
                    ("Budi Santoso".to_owned(), "base_pay", 10_000_000),
                    ("Budi Santoso".to_owned(), "cash_advance", -1_000_000),
                    ("Budi Santoso".to_owned(), "reimbursement", 250_000),
                ]
            );
            assert_eq!(seen.snapshot.as_ref().unwrap().total, 16_250_000);
            let claim = seen
                .lines
                .iter()
                .find(|line| line.source_type == "reimbursement_claim")
                .unwrap();
            assert!(claim.source_id.is_some() && claim.taxable);
            let installment = seen
                .lines
                .iter()
                .find(|line| line.source_type == "cash_advance_installment")
                .unwrap();
            assert!(installment.source_id.is_some() && !installment.taxable);
            let salary = seen.lines.iter().find(|line| line.source_type == "salary").unwrap();
            assert!(salary.source_id.is_some());

            // A preview takes nothing: the claim and the installment are still free.
            let claims =
                request_reimbursement::payable(&crate::domains::reimbursement::ports(), office.scope(), seen.to)
                    .await
                    .unwrap();
            assert_eq!(claims.len(), 1);
            assert!(claims[0].cutoff_id.is_none());
        })
        .await;
}

#[laravel::test(app = create)]
async fn composing_again_writes_over_the_draft_and_leaves_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let first = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let again = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();

            assert_eq!(first.snapshot.as_ref().unwrap().id, again.snapshot.as_ref().unwrap().id);
            assert_eq!(amounts(&first.lines), amounts(&again.lines));
            let all = ports()
                .cutoffs()
                .snapshots(office.scope(), again.cutoff.unwrap().id)
                .await
                .unwrap();
            assert_eq!(all.len(), 1);
        })
        .await;
}

#[laravel::test(app = create)]
async fn an_installment_the_pay_cannot_carry_is_left_out_and_opens_an_exception(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    // Budi's pay falls to a million from December, and half of it is the most an installment may take.
    office
        .finance
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 1_000_000 }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let seen = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();

            assert!(seen.lines.iter().all(|line| line.component.as_str() != "cash_advance"));
            assert_eq!(seen.exceptions.len(), 1);
            let one = &seen.exceptions[0];
            assert_eq!(
                (one.kind, one.status, one.amount),
                (ExceptionKind::DeductionFailed, ExceptionStatus::Open, 1_000_000)
            );

            // Composing again does not pile them up.
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let again = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(again.exceptions.len(), 1);
        })
        .await;
}

#[laravel::test(app = create)]
async fn the_one_who_composed_the_preview_may_not_lock_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .within(async || {
            let (sari, fina) = (user("sub-sari").await, user("sub-fina").await);
            assert_eq!(
                run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::UnknownCutoff
            );
            run_cutoff::prepare(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::SamePerson
            );

            let locked = run_cutoff::lock(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                (locked.state, locked.locked_by_sub.as_deref()),
                (CutoffState::Locked, Some("sub-sari"))
            );
            // The second to press is told it is done.
            assert_eq!(
                run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::NotPreview
            );
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_period_with_something_unsettled_is_not_locked(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    // Someone who works here and is paid nothing yet, and a month before that is still a draft.
    crate::testing::fixtures::workforce::employee("E-3", "Citra Dewi", "2025-01-06", None).await;

    office
        .within(async || {
            let (sari, fina) = (user("sub-sari").await, user("sub-fina").await);
            run_cutoff::prepare(&ports(), &office.tenant, &sari, "2026-11")
                .await
                .unwrap()
                .unwrap();
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();

            let readiness = run_cutoff::readiness(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert!(readiness.blockers.iter().any(|one| one.contains("Citra Dewi")));
            assert!(
                readiness
                    .blockers
                    .iter()
                    .any(|one| one.contains("2026-11 masih berupa draf"))
            );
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

#[laravel::test(app = create)]
async fn once_locked_nothing_that_happens_later_moves_a_line(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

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
    let before = office
        .within(async || {
            run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap()
        })
        .await;
    assert_eq!(before.snapshot.as_ref().unwrap().state, SnapshotState::Final);

    // A raise, and another claim agreed to, after the lock.
    office
        .finance
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 20_000_000 }),
        )
        .await
        .assert_redirect_back_without_errors();
    office.claim(&app, 100_000).await;

    office
        .within(async || {
            let after = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(amounts(&before.lines), amounts(&after.lines));
            assert_eq!(before.snapshot, after.snapshot);

            let sari = user("sub-sari").await;
            assert_eq!(
                run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::AlreadyFinal
            );
            // What the period carries is its own: the first claim is tied, the later one is free.
            let theirs = request_reimbursement::claims_of(
                &crate::domains::reimbursement::ports(),
                office.scope(),
                office.budi_id,
            )
            .await
            .unwrap();
            let tied = theirs.iter().filter(|claim| claim.cutoff_id.is_some()).count();
            assert_eq!((tied, theirs.len()), (1, 2));
            let lines =
                request_cash_advance::lines_for(&crate::domains::cash_advance::ports(), office.scope(), office.budi_id)
                    .await
                    .unwrap();
            let carried: Vec<_> = lines[0]
                .installments
                .iter()
                .filter(|one| one.cutoff_id.is_some())
                .collect();
            assert_eq!(carried.len(), 1);
            assert_eq!(carried[0].status, InstallmentStatus::Scheduled);
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_lock_is_refused_when_what_the_preview_carries_has_moved(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
        })
        .await;
    // Finance pays the claim outside payroll, after the preview was composed.
    let claim = office.budi.list(&app, "/reimbursements", "claims").await[0]["id"]
        .as_u64()
        .unwrap();
    office
        .hr
        .post(
            &app,
            &format!("/reimbursements/payments/{claim}"),
            json!({ "reference": "TRF-LUAR" }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .within(async || {
            let fina = user("sub-fina").await;
            assert_eq!(
                run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::Stale
            );
            let theirs = request_reimbursement::claims_of(
                &crate::domains::reimbursement::ports(),
                office.scope(),
                office.budi_id,
            )
            .await
            .unwrap();
            assert_eq!(theirs[0].status, ClaimStatus::Paid);
            assert!(theirs[0].cutoff_id.is_none());
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_claim_agreed_to_in_part_enters_the_period_for_the_sum_agreed_to(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office.claim_in_part(&app, 300_000, 200_000).await;

    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let seen = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();

            let mut claims: Vec<(i64, String)> = seen
                .lines
                .iter()
                .filter(|line| line.source_type == "reimbursement_claim")
                .map(|line| (line.amount, line.detail.clone()))
                .collect();
            claims.sort();
            assert_eq!(claims.len(), 2);
            assert_eq!(claims[0].0, 200_000);
            assert!(
                claims[0].1.contains("disetujui Rp 200.000 dari Rp 300.000"),
                "{}",
                claims[0].1
            );
            assert_eq!(claims[1], (250_000, "Taksi ke klien (10 Desember 2026)".to_owned()));
            assert_eq!(seen.snapshot.as_ref().unwrap().total, 16_450_000);
        })
        .await;
}

#[laravel::test(app = create)]
async fn an_installment_carries_its_interest_and_says_how_it_splits(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    // 3,000,000 over 3 months at 12% a year: 1,000,000 and 30,000 of interest each month.
    let office = bridge_at(&app, &platform, 3_000_000, 3, 1200).await;

    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let seen = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();

            let line = seen
                .lines
                .iter()
                .find(|line| line.source_type == "cash_advance_installment")
                .unwrap();
            assert_eq!(line.amount, -1_030_000);
            assert!(
                line.detail.contains("pokok Rp 1.000.000 + bunga Rp 30.000"),
                "{}",
                line.detail
            );
            assert_eq!(seen.snapshot.as_ref().unwrap().total, 16_220_000);
        })
        .await;
}

#[laravel::test(app = create)]
async fn the_share_of_the_pay_an_installment_may_take_is_held_against_all_of_it_with_the_interest(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge_at(&app, &platform, 3_000_000, 3, 1200).await;
    // Half of 2,040,000 is 1,020,000: a million of principal would fit, a million and 30,000 does not.
    office
        .finance
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 2_040_000 }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let seen = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();

            assert!(seen.lines.iter().all(|line| line.component.as_str() != "cash_advance"));
            assert_eq!(seen.exceptions.len(), 1);
            let one = &seen.exceptions[0];
            assert_eq!(
                (one.kind, one.status, one.amount),
                (ExceptionKind::DeductionFailed, ExceptionStatus::Open, 1_030_000)
            );
        })
        .await;
}

#[laravel::test(app = create)]
async fn the_same_pay_carries_the_installment_when_there_is_no_interest(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office
        .finance
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 2_040_000 }),
        )
        .await
        .assert_redirect_back_without_errors();

    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let seen = run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap();

            assert!(seen.exceptions.is_empty());
            assert!(
                seen.lines
                    .iter()
                    .any(|line| line.component.as_str() == "cash_advance" && line.amount == -1_000_000)
            );
        })
        .await;
}

/// Budi works two hours past the 14th's office day and asks for them; nobody has answered yet.
async fn asks_overtime(app: &Application, office: &super::common::Bridge) {
    crate::testing::fixtures::workforce::punched(
        office.budi_id,
        "2026-12-14",
        "2026-12-14T01:00:00Z",
        "2026-12-14T13:00:00Z",
    )
    .await;
    office
        .budi
        .post(
            app,
            "/overtime/requests",
            json!({ "work_date": "2026-12-14", "starts": "17:00", "ends": "19:00", "reason": "Tutup buku" }),
        )
        .await
        .assert_redirect_back_without_errors();
}

async fn agrees_to_overtime(app: &Application, office: &super::common::Bridge) {
    for waiting in office.andi.list(app, "/approvals", "waiting").await {
        let decide = waiting["decide_url"].as_str().unwrap().to_owned();
        office
            .andi
            .put(app, &decide, json!({ "approved": true, "level": 1 }))
            .await
            .assert_redirect_back_without_errors();
    }
}

async fn composed_by_sari(office: &super::common::Bridge) {
    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
        })
        .await;
}

async fn locked_by_fina(office: &super::common::Bridge) -> Result<CutoffState, PayrollRefusal> {
    office
        .within(async || {
            let fina = user("sub-fina").await;

            run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .map(|cutoff| cutoff.state)
        })
        .await
}

#[laravel::test(app = create)]
async fn a_lock_is_refused_when_overtime_was_agreed_to_after_the_preview(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    asks_overtime(&app, &office).await;
    composed_by_sari(&office).await;
    agrees_to_overtime(&app, &office).await;

    assert_eq!(locked_by_fina(&office).await, Err(PayrollRefusal::Stale));
    // Composed again, the overtime is in it and it locks.
    composed_by_sari(&office).await;
    assert_eq!(locked_by_fina(&office).await, Ok(CutoffState::Locked));
}

#[laravel::test(app = create)]
async fn a_lock_is_refused_when_a_salary_or_a_hire_came_after_the_preview(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    composed_by_sari(&office).await;
    office
        .finance
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 9_000_000 }),
        )
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(locked_by_fina(&office).await, Err(PayrollRefusal::Stale));
}
