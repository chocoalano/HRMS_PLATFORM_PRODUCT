//! What the repositories keep: a measure's recorded number through a rewrite, a child goal whose
//! parent is removed, the cycles that ask one reviewer, and nothing for another tenant's scope.

use laravel::testing::prelude::*;

use crate::domains::performance::{
    Decimal, Direction, GoalDetails, GoalKind, GoalLevel, GoalRepository as _, MeasureDetails, NewAssignment, NewGoal,
    Ports as _, Relation, ReviewRepository as _, ports,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, SELF, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

fn measure(id: Option<u64>, title: &str) -> MeasureDetails {
    MeasureDetails {
        id,
        title: title.to_owned(),
        direction: Direction::Maximize,
        target: Decimal::whole(10),
        unit: String::new(),
    }
}

fn goal(parent_id: Option<u64>, measures: Vec<MeasureDetails>) -> GoalDetails {
    GoalDetails {
        parent_id,
        kind: GoalKind::Okr,
        title: "Objektif".to_owned(),
        description: String::new(),
        weight: 0,
        measures,
    }
}

fn new(details: GoalDetails) -> NewGoal {
    NewGoal {
        cycle_id: 1,
        level: GoalLevel::Company,
        department: None,
        employee_id: None,
        details,
        client_key: None,
        created_by_sub: "sub-sari".to_owned(),
    }
}

#[laravel::test(app = create)]
async fn a_rewrite_keeps_what_was_recorded_and_removal_frees_the_children(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    Person::with(&app, &platform, "sub-sari", &SELF).await;
    let tenant: Tenant = tenant().await;

    in_tenant("maju-jaya", async || {
        let ports = ports();
        let goals = ports.goals();
        let scope = TenantScope::of(&tenant);
        let parent = goals
            .add(
                scope,
                new(goal(None, vec![measure(None, "Satu"), measure(None, "Dua")])),
            )
            .await
            .unwrap();
        let child = goals
            .add(scope, new(goal(Some(parent), vec![measure(None, "Anak")])))
            .await
            .unwrap();
        let before = goals.find(scope, parent).await.unwrap().unwrap();
        goals
            .record(
                scope,
                before.measures[1].id,
                Decimal::whole(7),
                "2026-12-14".parse().unwrap(),
            )
            .await
            .unwrap();

        // The second moves to the front, the first goes, one is new.
        let rewritten = goal(
            None,
            vec![measure(Some(before.measures[1].id), "Dua"), measure(None, "Tiga")],
        );
        goals.update(scope, parent, &rewritten).await.unwrap();
        let after = goals.find(scope, parent).await.unwrap().unwrap();
        assert_eq!(after.measures.len(), 2);
        assert_eq!(after.measures[0].id, before.measures[1].id);
        assert_eq!(after.measures[0].actual, Some(Decimal::whole(7)));
        assert_eq!(after.measures[1].title, "Tiga");
        assert_eq!(after.measures[1].actual, None);

        // Another tenant's scope finds nothing and changes nothing.
        let other = TenantScope::of(&Tenant {
            id: tenant.id + 1_000,
            ..tenant.clone()
        });
        assert!(goals.find(other, parent).await.unwrap().is_none());
        assert!(goals.shared(other, 1).await.unwrap().is_empty());
        goals.remove(other, parent).await.unwrap();
        assert!(goals.find(scope, parent).await.unwrap().is_some());

        goals.remove(scope, parent).await.unwrap();
        assert!(goals.find(scope, parent).await.unwrap().is_none());
        assert_eq!(goals.find(scope, child).await.unwrap().unwrap().parent_id, None);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_cycles_asking_a_reviewer_are_named_once_each(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    Person::with(&app, &platform, "sub-sari", &SELF).await;
    let tenant: Tenant = tenant().await;

    in_tenant("maju-jaya", async || {
        let ports = ports();
        let reviews = ports.reviews();
        let scope = TenantScope::of(&tenant);
        for (cycle, subject, reviewer) in [(2, 10, 7), (1, 11, 7), (2, 12, 7), (3, 10, 8)] {
            let asked = NewAssignment {
                subject_employee_id: subject,
                reviewer_employee_id: reviewer,
                relation: Relation::Manager,
            };
            reviews.add_assignment(scope, cycle, asked).await.unwrap();
        }

        assert_eq!(reviews.cycles_asking(scope, 7).await.unwrap(), [1, 2]);
        assert_eq!(reviews.cycles_asking(scope, 9).await.unwrap(), Vec::<u64>::new());
        let theirs = reviews.of_reviewer(scope, 2, 7).await.unwrap();
        let subjects: Vec<u64> = theirs.iter().map(|one| one.subject_employee_id).collect();
        assert_eq!(subjects, [10, 12]);
    })
    .await;
}
