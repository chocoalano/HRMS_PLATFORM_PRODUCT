//! Every dataset, read by those whose view is a part of the company: they are given their part and
//! nothing else, and the parts together are the whole. A dataset that forgets to ask who may be seen
//! fails here, because the loop is over what `datasets()` lists and not over what was remembered.

use std::collections::HashSet;

use laravel::testing::prelude::*;

use super::ats_metric_tests::seed_ats;
use super::attendance_metric_tests::seed_attendance;
use super::audience_tests::{World, day, reach_of, user, world};
use super::leave_metric_tests::seed_leave;
use super::lms_metric_tests::seed_lms;
use super::overtime_metric_tests::seed_overtime;
use super::payroll_metric_tests::seed_payroll;
use super::performance_metric_tests::{publish, seed_performance};
use crate::domains::analytics::{
    AnalyticsRefusal, Audience, Condition, DatasetSpec, FeedQuery, Filter, Period, Row, Value, datasets, ports,
    read_dataset,
};
use crate::testing::fixtures::{in_tenant, platform};

pub(super) async fn seed_everything(world: &World) {
    seed_attendance(world).await;
    seed_leave(world).await;
    seed_overtime(world).await;
    seed_payroll(world).await;
    seed_ats(world).await;
    seed_performance(world).await;
    // Its scores are only given out once the cycle is published.
    publish(world).await;
    seed_lms(world).await;
}

fn december() -> FeedQuery {
    FeedQuery::new(Period {
        from: day("2026-12-01"),
        to: day("2026-12-31"),
    })
}

async fn read(world: &World, sub: &str, spec: &DatasetSpec, query: &FeedQuery) -> Result<Vec<Row>, AnalyticsRefusal> {
    let user = user(sub).await;
    in_tenant("maju-jaya", async || {
        read_dataset::run(&ports(), &world.tenant, &user, spec, query).await
    })
    .await
    .unwrap()
    .map(|dataset| dataset.rows)
}

fn sorted(mut rows: Vec<Row>) -> Vec<String> {
    let mut lines: Vec<String> = rows.drain(..).map(|row| format!("{row:?}")).collect();
    lines.sort();

    lines
}

fn people(rows: &[Row]) -> HashSet<i64> {
    rows.iter().filter_map(|row| row.int("employee_id")).collect()
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn branch_limited_viewer_isolation_per_dataset(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_everything(&world).await;

    let mut leaks: Vec<String> = Vec::new();
    for spec in datasets().iter().filter(|spec| spec.floor == Audience::Own) {
        let key = spec.key;
        assert!(
            spec.field("employee_id").is_some() && spec.field("branch_id").is_some(),
            "{key} has no way to tell whose a row is"
        );
        let company = read(&world, "sub-sari", spec, &december()).await.unwrap();
        assert!(!company.is_empty(), "{key} has no row to check");

        let mut together = Vec::new();
        for (sub, branch) in [("sub-cabang", world.barat), ("sub-timur", world.timur)] {
            let rows = read(&world, sub, spec, &december()).await.unwrap();
            let (_, reached) = reach_of(&world, sub).await.unwrap();
            let reached: HashSet<i64> = reached.unwrap().into_iter().map(|id| id as i64).collect();

            // Their branch's people, and not one of anyone else's. A row may name no branch (a movement
            // is of the branch it was made for), but never another one.
            if !rows
                .iter()
                .all(|row| row.int("branch_id").is_none_or(|found| found == branch as i64))
            {
                leaks.push(format!("{key}: {sub} was given a row of another branch"));
            }
            if !people(&rows).is_subset(&reached) {
                leaks.push(format!("{key}: {sub} was given someone out of reach"));
            }
            together.extend(rows);
        }

        // The branches together are what the company is given.
        if sorted(together) != sorted(company) {
            leaks.push(format!("{key}: the branches together are not the company"));
        }
    }

    assert!(leaks.is_empty(), "{leaks:#?}");
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_branch_viewer_asking_for_another_branch_is_given_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_everything(&world).await;

    let mut leaks: Vec<String> = Vec::new();
    for spec in datasets().iter().filter(|spec| spec.floor == Audience::Own) {
        for (sub, other) in [("sub-cabang", world.timur), ("sub-timur", world.barat)] {
            let query = december().with(Filter::new("branch_id", Condition::Equals(Value::Int(other as i64))));
            let rows = read(&world, sub, spec, &query).await.unwrap();
            if !rows.is_empty() {
                leaks.push(format!(
                    "{}: {sub} asked for another branch and was given {} rows",
                    spec.key,
                    rows.len()
                ));
            }
            // Naming both is no better than naming none, but for the rows that name no branch at all.
            let both = december().with(Filter::new(
                "branch_id",
                Condition::OneOf(vec![Value::Int(world.barat as i64), Value::Int(world.timur as i64)]),
            ));
            let own = read(&world, sub, spec, &both).await.unwrap();
            let alone: Vec<Row> = read(&world, sub, spec, &december())
                .await
                .unwrap()
                .into_iter()
                .filter(|row| row.int("branch_id").is_some())
                .collect();
            if sorted(own) != sorted(alone) {
                leaks.push(format!(
                    "{}: {sub} naming both branches was not given just their own",
                    spec.key
                ));
            }
        }
    }

    assert!(leaks.is_empty(), "{leaks:#?}");
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn the_others_are_given_their_department_their_team_or_themselves(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_everything(&world).await;
    let ids = |list: &[u64]| -> HashSet<i64> { list.iter().map(|id| *id as i64).collect() };
    let mut leaks: Vec<String> = Vec::new();

    for spec in datasets().iter().filter(|spec| spec.floor == Audience::Own) {
        let department = read(&world, "sub-dewi", spec, &december()).await.unwrap();
        let team = read(&world, "sub-eko", spec, &december()).await.unwrap();
        let alone = read(&world, "sub-tamu", spec, &december()).await.unwrap();

        if !people(&department).is_subset(&ids(&[world.dewi, world.eko, world.fani])) {
            leaks.push(format!(
                "{}: the head of a department was given another department",
                spec.key
            ));
        }
        if !people(&team).is_subset(&ids(&[world.hana])) {
            leaks.push(format!("{}: a manager was given more than their team", spec.key));
        }
        if !alone.is_empty() {
            leaks.push(format!("{}: someone with no record was given rows", spec.key));
        }
    }

    assert!(leaks.is_empty(), "{leaks:#?}");
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn a_request_already_limited_limits_every_dataset(app: Application) {
    use std::sync::Arc;

    use crate::shared::tenancy::branch_access;

    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_everything(&world).await;
    let seen: HashSet<u64> = [world.dewi].into();
    let user = user("sub-sari").await;
    let mut leaks: Vec<String> = Vec::new();

    for spec in datasets().iter().filter(|spec| spec.floor == Audience::Own) {
        // HR reaches the company; the request they came on reaches one person.
        let rows = branch_access::within(Some(Arc::new(seen.clone())), async {
            in_tenant("maju-jaya", async || {
                read_dataset::run(&ports(), &world.tenant, &user, spec, &december()).await
            })
            .await
            .unwrap()
            .unwrap()
            .rows
        })
        .await;

        if !people(&rows).is_subset(&[world.dewi as i64].into()) {
            leaks.push(format!(
                "{}: a request that reaches one person was given others",
                spec.key
            ));
        }
    }

    assert!(leaks.is_empty(), "{leaks:#?}");
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn what_is_the_companys_alone_is_given_to_nobody_narrower(app: Application) {
    use std::sync::Arc;

    use crate::shared::tenancy::branch_access;

    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_everything(&world).await;
    let user = user("sub-sari").await;
    let mut leaks: Vec<String> = Vec::new();

    let company: Vec<&DatasetSpec> = datasets()
        .iter()
        .filter(|spec| spec.floor == Audience::Company)
        .collect();
    assert!(company.len() >= 4, "the money and the pipeline are the company's alone");
    for spec in company {
        let whole = read(&world, "sub-sari", spec, &december()).await.unwrap();
        if whole.is_empty() {
            leaks.push(format!("{}: nothing to check", spec.key));
        }
        // Not to a branch, a department, a team, or someone with no record, whatever they asked for.
        for sub in ["sub-cabang", "sub-timur", "sub-dewi", "sub-eko", "sub-tamu"] {
            if read(&world, sub, spec, &december()).await != Err(AnalyticsRefusal::BeyondScope) {
                leaks.push(format!("{}: {sub} was not refused", spec.key));
            }
        }
        // Nor to HR on a request that reaches only some of the people.
        let seen: HashSet<u64> = [world.dewi].into();
        let limited = branch_access::within(Some(Arc::new(seen)), async {
            in_tenant("maju-jaya", async || {
                read_dataset::run(&ports(), &world.tenant, &user, spec, &december()).await
            })
            .await
            .unwrap()
        })
        .await;
        if limited.map(|one| one.rows.len()) != Err(AnalyticsRefusal::BeyondScope) {
            leaks.push(format!("{}: a limited request was not refused", spec.key));
        }
    }

    assert!(leaks.is_empty(), "{leaks:#?}");
}
