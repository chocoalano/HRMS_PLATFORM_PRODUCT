//! A locked period given to finance, acknowledged, reconciled, and opened again.

use laravel::testing::prelude::*;
use serde_json::json;

use super::common::{Bridge, PERIOD, bridge, bridge_with, user};
use crate::domains::cash_advance::{AdvanceStatus, InstallmentStatus, request_cash_advance};
use crate::domains::payroll::{
    CutoffRepository as _, CutoffState, ExceptionKind, ExceptionStatus, PayrollRefusal, Ports as _, Resolution,
    SnapshotState, bridge_export, ports, run_cutoff,
};
use crate::domains::reimbursement::{ClaimStatus, request_reimbursement};
use crate::testing::fixtures::{create, platform};

/// The period composed by Sari and locked by Fina.
async fn locked(office: &Bridge) {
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

async fn budi_claims(office: &Bridge) -> Vec<crate::domains::reimbursement::Claim> {
    request_reimbursement::claims_of(&crate::domains::reimbursement::ports(), office.scope(), office.budi_id)
        .await
        .unwrap()
}

async fn budi_advance(office: &Bridge) -> request_cash_advance::Line {
    request_cash_advance::lines_for(&crate::domains::cash_advance::ports(), office.scope(), office.budi_id)
        .await
        .unwrap()
        .remove(0)
}

#[laravel::test(app = create)]
async fn the_export_is_the_same_however_often_it_is_asked_for(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            let first = bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let second = bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();

            assert_eq!(first.id, second.id);
            assert_eq!(first.checksum, second.checksum);
            assert_eq!(
                first.idempotency_key,
                format!("{}:2026-12:v1", office.tenant.sso_tenant_id)
            );
            assert_eq!(first.contract, "hrms.payroll.cutoff.v1");
            assert_eq!(first.payload["total"], 16_250_000);
            assert_eq!(first.payload["employees"].as_array().unwrap().len(), 2);
            let cutoff = ports().cutoffs().cutoff(office.scope(), PERIOD).await.unwrap().unwrap();
            assert_eq!(cutoff.state, CutoffState::Exported);
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_preview_is_not_given_to_finance(app: Application) {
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
            assert_eq!(
                bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::NotLocked
            );
        })
        .await;
}

#[laravel::test(app = create)]
async fn another_total_acknowledges_nothing_and_opens_an_exception(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-1", 16_000_000)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::TotalMismatch
            );
            let cutoff = ports().cutoffs().cutoff(office.scope(), PERIOD).await.unwrap().unwrap();
            assert_eq!(cutoff.state, CutoffState::Exported);
            let open = ports().cutoffs().exceptions(office.scope(), cutoff.id).await.unwrap();
            assert_eq!(open.len(), 1);
            assert_eq!(
                (open[0].kind, open[0].status, open[0].amount),
                (ExceptionKind::ExportMismatch, ExceptionStatus::Open, -250_000)
            );
            // The note is read by people: money is written the way they write it.
            assert_eq!(
                open[0].note.as_deref(),
                Some("Referensi BANK-1: diterima Rp 16.000.000")
            );
            // Nothing was paid or taken.
            assert_eq!(budi_claims(&office).await[0].status, ClaimStatus::Approved);
            assert_eq!(
                budi_advance(&office).await.installments[0].status,
                InstallmentStatus::Scheduled
            );

            // Another wrong total replaces the exception instead of adding to it.
            bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-2", 17_000_000)
                .await
                .unwrap()
                .unwrap_err();
            assert_eq!(
                ports()
                    .cutoffs()
                    .exceptions(office.scope(), cutoff.id)
                    .await
                    .unwrap()
                    .len(),
                1
            );
        })
        .await;
}

#[laravel::test(app = create)]
async fn the_right_total_pays_the_claims_and_takes_the_installments(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            let ack = |reference: &'static str| {
                let (tenant, fina) = (office.tenant.clone(), fina.clone());
                async move {
                    bridge_export::acknowledge(&ports(), &tenant, &fina, PERIOD, reference, 16_250_000)
                        .await
                        .unwrap()
                }
            };
            assert_eq!(
                bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-1", 16_250_000)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::NotExported
            );
            bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-1", 16_000_000)
                .await
                .unwrap()
                .unwrap_err();

            let cutoff = ack("BANK-1").await.unwrap();
            assert_eq!(cutoff.state, CutoffState::Acknowledged);
            let claim = &budi_claims(&office).await[0];
            assert_eq!(
                (claim.status, claim.paid_ref.as_deref()),
                (ClaimStatus::Paid, Some("BANK-1"))
            );
            let advance = budi_advance(&office).await;
            assert_eq!(advance.installments[0].status, InstallmentStatus::Deducted);
            assert_eq!(advance.advance.status, AdvanceStatus::Active);
            // The mismatch that came first is closed with the acknowledgement.
            let exceptions = ports().cutoffs().exceptions(office.scope(), cutoff.id).await.unwrap();
            assert!(exceptions.iter().all(|one| one.status == ExceptionStatus::Resolved));

            // The same reference again writes nothing; another one is refused.
            let again = ack("BANK-1").await.unwrap();
            assert_eq!(again.state, CutoffState::Acknowledged);
            assert_eq!(ack("BANK-2").await.unwrap_err(), PayrollRefusal::DuplicateAck);
            assert_eq!(budi_claims(&office).await[0].paid_ref.as_deref(), Some("BANK-1"));
        })
        .await;
}

#[laravel::test(app = create)]
async fn the_last_installment_taken_settles_the_advance_and_opening_the_period_revives_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    // One installment, so that the first period to take it is the last.
    let office = bridge_with(&app, &platform, 1_000_000, 1).await;
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-1", 16_250_000)
                .await
                .unwrap()
                .unwrap();
            let advance = budi_advance(&office).await;
            assert_eq!(advance.advance.status, AdvanceStatus::Settled);
            assert!(advance.advance.settled_on.is_some());

            bridge_export::reopen(&ports(), &office.tenant, &fina, PERIOD, "Salah total")
                .await
                .unwrap()
                .unwrap();
            let advance = budi_advance(&office).await;
            assert_eq!(advance.advance.status, AdvanceStatus::Active);
            assert!(advance.advance.settled_on.is_none());
            assert_eq!(advance.installments[0].status, InstallmentStatus::Scheduled);
        })
        .await;
}

#[laravel::test(app = create)]
async fn opening_a_period_again_needs_a_reason_and_makes_a_new_version(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let (sari, fina) = (user("sub-sari").await, user("sub-fina").await);
            assert_eq!(
                bridge_export::reopen(&ports(), &office.tenant, &fina, PERIOD, "  ")
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::NeedsReason
            );
            let opened = bridge_export::reopen(&ports(), &office.tenant, &fina, PERIOD, "Gaji Budi salah")
                .await
                .unwrap()
                .unwrap();
            assert_eq!((opened.state, opened.version), (CutoffState::Preview, 2));
            assert_eq!(opened.reopen_reason.as_deref(), Some("Gaji Budi salah"));

            // What it carried is let go, and the old snapshot stays as it was.
            assert!(budi_claims(&office).await[0].cutoff_id.is_none());
            assert!(budi_advance(&office).await.installments[0].cutoff_id.is_none());
            let kept = ports().cutoffs().snapshots(office.scope(), opened.id).await.unwrap();
            assert_eq!(kept.len(), 1);
            assert_eq!((kept[0].version, kept[0].state), (1, SnapshotState::Superseded));
            assert_eq!(kept[0].total, 16_250_000);

            // Locking waits for a new preview; then each is tied exactly once, under the new version.
            assert_eq!(
                run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::NotPrepared
            );
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                budi_claims(&office)
                    .await
                    .iter()
                    .filter(|one| one.cutoff_id == Some(opened.id))
                    .count(),
                1
            );
            let given = bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(given.version, 2);
            assert!(given.idempotency_key.ends_with(":2026-12:v2"));
        })
        .await;
}

#[laravel::test(app = create)]
async fn opening_an_acknowledged_period_puts_back_what_it_paid_and_took(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-1", 16_250_000)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(budi_claims(&office).await[0].status, ClaimStatus::Paid);

            bridge_export::reopen(&ports(), &office.tenant, &fina, PERIOD, "Salah total")
                .await
                .unwrap()
                .unwrap();
            let claim = &budi_claims(&office).await[0];
            assert_eq!(
                (claim.status, claim.cutoff_id, claim.paid_ref.clone()),
                (ClaimStatus::Approved, None, None)
            );
            let installment = &budi_advance(&office).await.installments[0];
            assert_eq!(
                (installment.status, installment.cutoff_id),
                (InstallmentStatus::Scheduled, None)
            );
        })
        .await;
}

#[laravel::test(app = create)]
async fn what_finance_decides_about_an_installment_the_pay_could_not_carry(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office
        .finance
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 1_000_000 }),
        )
        .await
        .assert_redirect_back_without_errors();
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            let cutoff = ports().cutoffs().cutoff(office.scope(), PERIOD).await.unwrap().unwrap();
            let exception = ports()
                .cutoffs()
                .exceptions(office.scope(), cutoff.id)
                .await
                .unwrap()
                .remove(0);
            // The installment is marked failed, and carried by no period.
            assert_eq!(
                budi_advance(&office).await.installments[0].status,
                InstallmentStatus::Failed
            );

            assert_eq!(
                bridge_export::resolve_exception(&ports(), &office.tenant, &fina, exception.id, Resolution::Waive, "")
                    .await
                    .unwrap()
                    .unwrap_err(),
                PayrollRefusal::NeedsReason
            );
            assert_eq!(
                bridge_export::resolve_exception(
                    &ports(),
                    &office.tenant,
                    &fina,
                    exception.id,
                    Resolution::Dismiss,
                    "x"
                )
                .await
                .unwrap()
                .unwrap_err(),
                PayrollRefusal::BadResolution
            );
            bridge_export::resolve_exception(&ports(), &office.tenant, &fina, exception.id, Resolution::Postpone, "")
                .await
                .unwrap()
                .unwrap();
            let advance = budi_advance(&office).await;
            // Moved to the end: the schedule has a fourth, and the failed one is waived.
            assert_eq!(advance.installments.len(), 4);
            assert!(
                advance
                    .installments
                    .iter()
                    .any(|one| one.status == InstallmentStatus::Waived)
            );
            assert_eq!(
                bridge_export::resolve_exception(
                    &ports(),
                    &office.tenant,
                    &fina,
                    exception.id,
                    Resolution::Postpone,
                    ""
                )
                .await
                .unwrap()
                .unwrap_err(),
                PayrollRefusal::AlreadyResolved
            );
        })
        .await;
}

/// The exception page answers on the field `reason` and on `period`: the dialog shows both.
#[laravel::test(app = create)]
async fn the_page_says_why_an_installment_cannot_be_settled_yet_or_without_a_reason(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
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
        .hr
        .post(&app, "/payroll/cutoffs", json!({ "month": PERIOD }))
        .await
        .assert_redirect_to("/payroll/cutoffs/2026-12");

    // In preview nothing is settled: the refusal names the period, which the dialog shows as a banner.
    office
        .finance
        .put(&app, "/payroll/exceptions/1", json!({ "decision": "postpone" }))
        .await
        .assert_redirect_back_with_errors(&["period"]);

    office
        .finance
        .post(&app, "/payroll/cutoffs/2026-12/lock", json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .finance
        .put(
            &app,
            "/payroll/exceptions/1",
            json!({ "decision": "waive", "note": "" }),
        )
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    office
        .finance
        .put(
            &app,
            "/payroll/exceptions/1",
            json!({ "decision": "waive", "note": "Dihapus manajemen" }),
        )
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn settling_early_closes_the_failed_deduction_of_that_advance(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    office
        .finance
        .post(
            &app,
            "/payroll/salaries",
            json!({ "employee_id": office.budi_id, "effective_from": "2026-12-01", "basic": 1_000_000 }),
        )
        .await
        .assert_redirect_back_without_errors();
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            let id = budi_advance(&office).await.advance.id;
            request_cash_advance::settle_early(
                &crate::domains::cash_advance::ports(),
                &office.tenant,
                &fina,
                id,
                "TRF-LUNAS",
            )
            .await
            .unwrap()
            .unwrap();

            let cutoff = ports().cutoffs().cutoff(office.scope(), PERIOD).await.unwrap().unwrap();
            let exceptions = ports().cutoffs().exceptions(office.scope(), cutoff.id).await.unwrap();
            assert_eq!(exceptions.len(), 1);
            assert_eq!(exceptions[0].status, ExceptionStatus::Resolved);
        })
        .await;
}

#[laravel::test(app = create)]
async fn an_acknowledgement_repeated_with_another_total_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let fina = user("sub-fina").await;
            bridge_export::export(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let ack = async |total: i64| {
                bridge_export::acknowledge(&ports(), &office.tenant, &fina, PERIOD, "BANK-1", total)
                    .await
                    .unwrap()
            };
            ack(16_250_000).await.unwrap();

            assert!(ack(16_250_001).await.is_err());
            ack(16_250_000).await.unwrap();
        })
        .await;
}
