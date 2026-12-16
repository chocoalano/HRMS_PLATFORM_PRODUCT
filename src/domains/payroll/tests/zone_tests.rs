//! The company's time zone meets payroll: a period whose figures are fixed makes a change ask to be
//! confirmed, and a month turns by the company's clock.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::common::{PERIOD, bridge, user};
use crate::domains::organization::{self, ZoneRefusal, manage_time_zone};
use crate::domains::payroll::{ports, run_cutoff};
use crate::shared::audit::AuditEvent;
use crate::shared::tenancy::zone;
use crate::testing::fixtures::{create, in_tenant, platform};

#[laravel::test(app = create)]
async fn a_locked_period_asks_for_the_change_to_be_confirmed_and_the_confirmation_is_audited(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;

    // A period only previewed is recomputed anyway: nothing is fixed yet.
    office
        .within(async || {
            let sari = user("sub-sari").await;
            run_cutoff::prepare(&ports(), &office.tenant, &sari, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let seen = manage_time_zone::overview(&organization::ports(), office.scope())
                .await
                .unwrap();
            assert_eq!(seen.fixed_periods, 0);
        })
        .await;

    office
        .within(async || {
            let (sari, fina) = (user("sub-sari").await, user("sub-fina").await);
            run_cutoff::lock(&ports(), &office.tenant, &fina, PERIOD)
                .await
                .unwrap()
                .unwrap();
            let ports = organization::ports();
            let seen = manage_time_zone::overview(&ports, office.scope()).await.unwrap();
            assert_eq!(seen.fixed_periods, 1);

            // Unknown names are refused before anything else is asked.
            let unknown = manage_time_zone::change(&ports, &office.tenant, &sari, "Asia/Atlantis", true)
                .await
                .unwrap();
            assert_eq!(unknown, Err(ZoneRefusal::Unknown));
            let unsure = manage_time_zone::change(&ports, &office.tenant, &sari, "Asia/Makassar", false)
                .await
                .unwrap();
            assert_eq!(unsure, Err(ZoneRefusal::PeriodsFixed(1)));
            assert_eq!(zone::current(office.scope()).await.unwrap().name(), "Asia/Jakarta");
            assert!(
                AuditEvent::query()
                    .get()
                    .await
                    .unwrap()
                    .iter()
                    .all(|one| one.action != "organization.time_zone_changed")
            );

            manage_time_zone::change(&ports, &office.tenant, &sari, "Asia/Makassar", true)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(zone::current(office.scope()).await.unwrap().name(), "Asia/Makassar");
            let trail: Vec<_> = AuditEvent::query()
                .get()
                .await
                .unwrap()
                .into_iter()
                .filter(|one| one.action == "organization.time_zone_changed")
                .collect();
            assert_eq!(trail.len(), 1);
            assert_eq!(trail[0].meta.0["fixed_periods"], 1);
        })
        .await;

    // The figures of the locked period did not move.
    let seen = office
        .within(async || {
            run_cutoff::overview(&ports(), office.scope(), PERIOD)
                .await
                .unwrap()
                .unwrap()
        })
        .await;
    assert_eq!(seen.cutoff.unwrap().state, crate::domains::payroll::CutoffState::Locked);
}

/// 20:00 UTC on 30 November is 03:00 on 1 December in Jakarta: the month the page opens on.
#[laravel::test(app = create)]
async fn the_month_a_page_opens_on_turns_by_the_company_clock(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    app.travel_to("2026-11-30T20:00:00Z".parse::<Timestamp>().unwrap());

    let month = |who: &crate::testing::fixtures::workforce::Person| who.get(&app, "/payroll");
    month(&office.hr)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("month", "2026-12");

    in_tenant("maju-jaya", async || {
        zone::save(office.scope(), &zone::TenantZone::named("America/Los_Angeles").unwrap())
            .await
            .unwrap();
    })
    .await;
    month(&office.hr)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("month", "2026-11");
}
