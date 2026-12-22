//! What payroll gives those who count the workforce: the periods that were locked, from the snapshot
//! that was locked, and nothing from a period that is still being composed or was opened again.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::testing::prelude::*;

use super::common::{Bridge, PERIOD, bridge, user};
use crate::domains::payroll::{
    CutoffRepository as _, CutoffState, Ports as _, bridge_export, ports, report_payroll, run_cutoff, share_figures,
};
use crate::shared::tenancy::branch_access;
use crate::testing::fixtures::{create, platform};

fn end_of_year() -> laravel::time::civil::Date {
    "2026-12-31".parse().unwrap()
}

/// Composed by HR, locked by finance.
async fn locked(office: &Bridge) {
    office
        .within(async || {
            let (hr, finance) = (user("sub-sari").await, user("sub-fina").await);
            run_cutoff::prepare(&ports(), &office.tenant, &hr, PERIOD)
                .await
                .unwrap()
                .unwrap();
            run_cutoff::lock(&ports(), &office.tenant, &finance, PERIOD)
                .await
                .unwrap()
                .unwrap();
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_period_still_being_composed_is_not_published(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    office
        .within(async || {
            let hr = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &hr, PERIOD)
                .await
                .unwrap()
                .unwrap();

            let periods = share_figures::periods(&ports(), office.scope(), end_of_year())
                .await
                .unwrap();
            let people = share_figures::people(&ports(), office.scope(), "2026-12-01".parse().unwrap(), end_of_year())
                .await
                .unwrap();

            // The preview has money in it, and none of it is read.
            assert!(periods.is_empty(), "{periods:?}");
            assert!(people.is_empty(), "{people:?}");
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_locked_period_is_published_from_its_final_snapshot_and_is_the_report(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let scope = office.scope();
            let periods = share_figures::periods(&ports(), scope, end_of_year()).await.unwrap();
            let people = share_figures::people(&ports(), scope, "2026-12-01".parse().unwrap(), end_of_year())
                .await
                .unwrap();
            let report = report_payroll::report(&ports(), scope, "2026-12-14".parse().unwrap())
                .await
                .unwrap();
            let report = &report.periods[0];

            assert_eq!(periods.len(), 1);
            let one = &periods[0];
            assert_eq!((one.period.as_str(), one.state, one.version), (PERIOD, "locked", 1));
            // Both base pays and Budi's claim are earned; his advance installment is taken back.
            assert_eq!((one.gross, one.net, one.employees), (17_250_000, 16_250_000, 2));
            assert_eq!(
                (one.net, one.overtime, one.employees as usize),
                (report.total, report.overtime, report.employees)
            );
            let snapshot = ports()
                .cutoffs()
                .snapshot(scope, report.cutoff.id, crate::domains::payroll::SnapshotState::Final)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(one.snapshot_id, snapshot.id);
            assert_eq!(one.rule_version, snapshot.rule_version);

            // The people of the period add up to the period.
            assert_eq!(people.len(), 2);
            assert_eq!(people.iter().map(|one| one.net).sum::<i64>(), one.net);
            assert_eq!(people.iter().map(|one| one.gross).sum::<i64>(), one.gross);
            let budi = people.iter().find(|one| one.employee_id == office.budi_id).unwrap();
            assert_eq!(
                (budi.gross, budi.net, budi.snapshot_id),
                (10_250_000, 9_250_000, snapshot.id)
            );
        })
        .await;
}

#[laravel::test(app = create)]
async fn a_period_opened_again_leaves_until_it_is_locked_under_a_new_version(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let scope = office.scope();
            let finance = user("sub-fina").await;
            let first = share_figures::periods(&ports(), scope, end_of_year()).await.unwrap()[0].snapshot_id;
            bridge_export::reopen(&ports(), &office.tenant, &finance, PERIOD, "Salah hitung")
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                ports().cutoffs().cutoff(scope, PERIOD).await.unwrap().unwrap().state,
                CutoffState::Preview
            );

            // Open again, it is a simulation, and a simulation is not read.
            assert!(
                share_figures::periods(&ports(), scope, end_of_year())
                    .await
                    .unwrap()
                    .is_empty()
            );

            let hr = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &hr, PERIOD)
                .await
                .unwrap()
                .unwrap();
            run_cutoff::lock(&ports(), &office.tenant, &finance, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let again = share_figures::periods(&ports(), scope, end_of_year()).await.unwrap();

            assert_eq!(again.len(), 1);
            assert_eq!(again[0].version, 2);
            assert_ne!(again[0].snapshot_id, first);
        })
        .await;
}

#[laravel::test(app = create)]
async fn the_people_given_are_those_the_request_may_see(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    locked(&office).await;

    office
        .within(async || {
            let seen: HashSet<u64> = [office.budi_id].into();
            let people = branch_access::within(Some(Arc::new(seen)), async {
                share_figures::people(&ports(), office.scope(), "2026-12-01".parse().unwrap(), end_of_year())
                    .await
                    .unwrap()
            })
            .await;

            assert_eq!(
                people.iter().map(|one| one.employee_id).collect::<Vec<_>>(),
                [office.budi_id]
            );
        })
        .await;
}
