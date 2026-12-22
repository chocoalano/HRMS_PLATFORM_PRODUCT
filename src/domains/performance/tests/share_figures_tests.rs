//! What performance gives those who count the workforce: where goals and reviews stand, and a score
//! only once its cycle was published, and only of those the request may see.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::performance::{
    Cadence, CycleDetails, CycleRepository as _, CycleSettings, CycleStatus, Decimal, NewParticipant, NewResult,
    ParticipantScope, Ports as _, ResultRepository as _, ResultSheet, approved_results, ports, share_figures,
};
use crate::shared::tenancy::{TenantScope, branch_access};
use crate::testing::fixtures::workforce::{Person, SELF, employee, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

fn day(text: &str) -> laravel::time::civil::Date {
    text.parse().unwrap()
}

#[laravel::test(app = create)]
async fn a_score_is_given_only_once_published_and_only_to_those_it_may_reach(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    Person::with(&app, &platform, "sub-sari", &SELF).await;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;
    let siti = employee("E-2", "Siti Rahma", "2024-03-01", None).await;
    let scope = TenantScope::of(&tenant().await);

    in_tenant("maju-jaya", async || {
        let ports = ports();
        let details = CycleDetails {
            name: "Siklus 2026".to_owned(),
            starts_on: day("2026-01-01"),
            ends_on: day("2026-12-31"),
            join_until: day("2026-12-01"),
            scope: ParticipantScope::All,
            cadence: Cadence::Monthly,
            settings: CycleSettings::default(),
        };
        let cycle = ports.cycles().add(scope, &details, "sub-sari", None).await.unwrap();
        for who in [budi, siti] {
            let new = NewParticipant {
                employee_id: who,
                manager_employee_id: None,
                department: None,
                position: None,
                branch: None,
            };
            ports.cycles().add_participant(scope, cycle.id, new).await.unwrap();
            let result = NewResult {
                employee_id: who,
                department: None,
                plan_version: 1,
                kpi: None,
                competency: None,
                raw: Some(Decimal::whole(4)),
                potential: None,
                sheet: ResultSheet::default(),
            };
            ports.results().add_result(scope, cycle.id, result).await.unwrap();
        }
        let from = day("2026-12-01");
        let to = day("2026-12-31");

        // A draft is not run yet: nothing of it.
        assert!(share_figures::goals(&ports, scope, from, to).await.unwrap().is_empty());
        for (at, now) in [
            (CycleStatus::Draft, CycleStatus::GoalSetting),
            (CycleStatus::GoalSetting, CycleStatus::InProgress),
            (CycleStatus::InProgress, CycleStatus::Review),
            (CycleStatus::Review, CycleStatus::Calibration),
        ] {
            ports
                .cycles()
                .transition(scope, cycle.id, at, now, day("2026-12-10"))
                .await
                .unwrap();
        }
        // Scored, and not published: the goals are there, the score is not.
        assert_eq!(share_figures::goals(&ports, scope, from, to).await.unwrap().len(), 2);
        assert!(
            share_figures::results(&ports, scope, from, to)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(approved_results(scope, cycle.id).await.unwrap().is_empty());

        ports
            .cycles()
            .transition(
                scope,
                cycle.id,
                CycleStatus::Calibration,
                CycleStatus::Published,
                day("2026-12-12"),
            )
            .await
            .unwrap();
        let scores = share_figures::results(&ports, scope, from, to).await.unwrap();
        assert_eq!(scores.len(), 2);
        assert!(scores.iter().all(|one| one.score_hundredths == 400));
        // They are what `approved_results` hands to whatever decides bonuses.
        let approved = approved_results(scope, cycle.id).await.unwrap();
        assert_eq!(approved.len(), scores.len());

        // A cycle that ended before the period is not of it.
        assert!(
            share_figures::results(&ports, scope, day("2027-02-01"), day("2027-02-28"))
                .await
                .unwrap()
                .is_empty()
        );
        // And a request that reaches only Budi is given only Budi.
        let seen: HashSet<u64> = [budi].into();
        let limited = branch_access::within(Some(Arc::new(seen)), async {
            share_figures::results(&ports, scope, from, to).await.unwrap()
        })
        .await;
        assert_eq!(
            limited.iter().map(|one| one.who.employee_id).collect::<Vec<_>>(),
            [budi]
        );
    })
    .await;
}
