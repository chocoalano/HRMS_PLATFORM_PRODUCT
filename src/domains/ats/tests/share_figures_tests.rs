//! What recruitment gives those who count the workforce: the same applications the funnel report
//! counts, and nobody who applied.

use std::collections::{BTreeSet, HashSet};

use super::reporting_flow_tests::{counts_after_the_hire, three_applicants};
use crate::domains::ats::{Period, ports, report_recruitment, share_figures};
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant, platform};
use laravel::testing::prelude::*;

use super::pipeline_flow_tests::office;

fn december() -> Period {
    Period {
        from: "2026-12-01".parse().unwrap(),
        to: "2026-12-31".parse().unwrap(),
    }
}

#[laravel::test(app = create)]
async fn the_pipeline_is_what_the_funnel_and_the_time_to_hire_report_count(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = Box::pin(three_applicants(&app, &office)).await;
    Box::pin(counts_after_the_hire(&app, &platform, &set)).await;
    let scope = TenantScope::of(&tenant().await);

    in_tenant("maju-jaya", async || {
        let rows = share_figures::pipeline(&ports(), scope, december().from, december().to)
            .await
            .unwrap();
        let report = report_recruitment::funnel(&ports(), scope, december()).await.unwrap();
        let overview = report_recruitment::overview(&ports(), scope, december()).await.unwrap();

        // Each stage of the report has as many applications as it has applications in the rows, and
        // as many of them ended there.
        assert_eq!(
            rows.iter().map(|row| row.application_id).collect::<HashSet<_>>().len(),
            3
        );
        for stage in &report.stages {
            let here: Vec<_> = rows
                .iter()
                .filter(|row| {
                    row.stage
                        .as_ref()
                        .is_some_and(|name| name.to_lowercase() == stage.name.to_lowercase())
                })
                .collect();
            let reached: BTreeSet<u64> = here.iter().map(|row| row.application_id).collect();
            let rejected = here
                .iter()
                .filter(|row| row.ended_here && row.status == "rejected")
                .count();
            assert_eq!(
                (reached.len(), rejected),
                (stage.reached, stage.rejected),
                "{}",
                stage.name
            );
        }
        // The one who was taken on took as long as the report says, from the day the requisition opened.
        let hired: Vec<_> = rows.iter().filter(|row| row.hired_on.is_some()).collect();
        assert_eq!(
            hired.iter().map(|row| row.application_id).collect::<HashSet<_>>().len(),
            1
        );
        let one = hired[0];
        let days = (one.hired_on.unwrap() - one.opened_on.unwrap()).get_days();
        assert_eq!(
            Some(u32::try_from(days).unwrap()),
            overview.time_to_hire.days_from_opening
        );
        // And the one offer was accepted, as the report counts it.
        let offered: Vec<_> = rows.iter().filter(|row| row.offer_status.is_some()).collect();
        assert!(offered.iter().all(|row| row.offer_status == Some("accepted")));
        assert_eq!(overview.offers.accepted, 1);

        // A month in which nothing happened has no row.
        let later = share_figures::pipeline(
            &ports(),
            scope,
            "2027-01-01".parse().unwrap(),
            "2027-02-01".parse().unwrap(),
        )
        .await
        .unwrap();
        assert!(later.is_empty(), "{later:?}");
        let requisitions = share_figures::requisitions(&ports(), scope, december().from, december().to)
            .await
            .unwrap();
        assert_eq!(requisitions.len(), 1);
        assert_eq!(requisitions[0].hired, 1);
    })
    .await;
}
