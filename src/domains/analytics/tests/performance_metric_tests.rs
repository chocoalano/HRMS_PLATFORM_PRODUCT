//! The performance metrics: how far goals and reviews got, which say little of anyone; and the scores,
//! which are not read before the cycle was published, by a manager no more than by the company, and
//! are not said of so few that they are said of one.

use laravel::testing::prelude::*;

use super::audience_tests::{World, day, user, world};
use super::metric_tests::{december, figure};
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::{
    Audience, FeedQuery, MetricKey, PERFORMANCE_GOALS, PERFORMANCE_RESULTS, PERFORMANCE_REVIEWS, Reading, Row,
    Sensitivity, Settings, SettingsRepository as _, Value, compute_metrics, dataset, definition, ports, read_dataset,
};
use crate::domains::performance::{
    Cadence, CycleDetails, CycleRepository as _, CycleSettings, CycleStatus, Decimal, Direction, GoalDetails, GoalKind,
    GoalLevel, GoalRepository as _, MeasureDetails, NewAssignment, NewGoal, NewParticipant, NewResult,
    ParticipantScope, PlanState, PlanStatus, Ports as _, Relation, ResultRepository as _, ResultSheet,
    ReviewRepository as _,
};
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::{in_tenant, platform};

fn people(world: &World) -> [u64; 6] {
    [world.dewi, world.eko, world.fani, world.gita, world.hana, world.iwan]
}

/// A cycle of the year, six people in it with their goals approved. Dewi, Eko and Fani reached their goal,
/// the others did not. Everyone's own and manager's review was asked for; Dewi's, Eko's and Fani's were
/// sent. The scores are in, and the cycle is in calibration: it is not out yet.
pub(super) async fn seed_performance(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        let ports = crate::domains::performance::ports();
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
        for (from, to) in [
            (CycleStatus::Draft, CycleStatus::GoalSetting),
            (CycleStatus::GoalSetting, CycleStatus::InProgress),
            (CycleStatus::InProgress, CycleStatus::Review),
            (CycleStatus::Review, CycleStatus::Calibration),
        ] {
            assert!(
                ports
                    .cycles()
                    .transition(scope, cycle.id, from, to, day("2026-12-10"))
                    .await
                    .unwrap()
            );
        }
        for (index, who) in people(world).into_iter().enumerate() {
            let participant = NewParticipant {
                employee_id: who,
                manager_employee_id: None,
                department: None,
                position: None,
                branch: None,
            };
            ports
                .cycles()
                .add_participant(scope, cycle.id, participant)
                .await
                .unwrap();
            let reached = index < 3;
            let goal = NewGoal {
                cycle_id: cycle.id,
                level: GoalLevel::Individual,
                department: None,
                employee_id: Some(who),
                details: GoalDetails {
                    parent_id: None,
                    kind: GoalKind::Okr,
                    title: "Sasaran".to_owned(),
                    description: String::new(),
                    weight: 100,
                    measures: vec![MeasureDetails {
                        id: None,
                        title: "Ukuran".to_owned(),
                        direction: Direction::Maximize,
                        target: Decimal::whole(10),
                        unit: String::new(),
                    }],
                },
                client_key: None,
                created_by_sub: "sub-sari".to_owned(),
            };
            ports.goals().add(scope, goal).await.unwrap();
            let assignment = |relation| NewAssignment {
                subject_employee_id: who,
                reviewer_employee_id: who,
                relation,
            };
            for relation in [Relation::Own, Relation::Manager] {
                ports
                    .reviews()
                    .add_assignment(scope, cycle.id, assignment(relation))
                    .await
                    .unwrap();
            }
            let result = NewResult {
                employee_id: who,
                department: None,
                plan_version: 1,
                kpi: None,
                competency: None,
                raw: Some(Decimal::whole(3 + i64::from(reached))),
                potential: None,
                sheet: ResultSheet::default(),
            };
            ports.results().add_result(scope, cycle.id, result).await.unwrap();
        }
        for participant in ports.cycles().participants(scope, cycle.id).await.unwrap() {
            let plan = PlanState {
                status: PlanStatus::Approved,
                version: 1,
                note: None,
                submitted_on: Some(day("2026-02-01")),
                decided_on: Some(day("2026-02-02")),
                decided_by_sub: Some("sub-sari".to_owned()),
            };
            ports.cycles().set_plan(scope, participant.id, &plan).await.unwrap();
        }
        let reached: Vec<u64> = people(world)[..3].to_vec();
        for goal in ports.goals().of_cycle(scope, cycle.id).await.unwrap() {
            let actual = if goal.employee_id.is_some_and(|id| reached.contains(&id)) {
                10
            } else {
                4
            };
            for measure in goal.measures {
                ports
                    .goals()
                    .record(scope, measure.id, Decimal::whole(actual), day("2026-12-05"))
                    .await
                    .unwrap();
            }
        }
        for assignment in ports.reviews().assignments(scope, cycle.id).await.unwrap() {
            if reached.contains(&assignment.subject_employee_id) {
                ports
                    .reviews()
                    .close_assignment(scope, assignment.id, None)
                    .await
                    .unwrap();
            }
        }
    })
    .await;
}

pub(super) async fn publish(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        let ports = crate::domains::performance::ports();
        let cycle = ports.cycles().list(scope).await.unwrap().remove(0);
        for result in ports.results().results(scope, cycle.id).await.unwrap() {
            ports
                .results()
                .publish(scope, result.id, Some(5), day("2026-12-12"))
                .await
                .unwrap();
        }
        assert!(
            ports
                .cycles()
                .transition(
                    scope,
                    cycle.id,
                    CycleStatus::Calibration,
                    CycleStatus::Published,
                    day("2026-12-12")
                )
                .await
                .unwrap()
        );
    })
    .await;
}

async fn with_threshold(world: &World, threshold: u8) {
    let settings = Settings {
        privacy_threshold: threshold,
        ..Settings::default()
    };
    in_tenant("maju-jaya", async || {
        PostgresSettingsRepository
            .save(TenantScope::of(&world.tenant), &settings)
            .await
            .unwrap();
    })
    .await;
}

async fn rows(world: &World, sub: &str, spec: &crate::domains::analytics::DatasetSpec) -> Vec<Row> {
    let user = user(sub).await;
    in_tenant("maju-jaya", async || {
        read_dataset::run(&ports(), &world.tenant, &user, spec, &FeedQuery::new(december())).await
    })
    .await
    .unwrap()
    .unwrap()
    .rows
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn performance_results_hidden_until_published_and_suppressed_under_threshold(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_performance(&world).await;

    // The scores are in and the committee has not published them: there is no score to read, by the
    // company, by a department, or by the person they are of; the goals and reviews are.
    for sub in ["sub-sari", "sub-dewi", "sub-eko"] {
        assert!(rows(&world, sub, &PERFORMANCE_RESULTS).await.is_empty(), "{sub}");
    }
    assert_eq!(rows(&world, "sub-sari", &PERFORMANCE_GOALS).await.len(), 6);

    publish(&world).await;
    let scores = rows(&world, "sub-sari", &PERFORMANCE_RESULTS).await;
    assert_eq!(scores.len(), 6);
    // Three reached theirs and scored four; the others, three. In hundredths of the scale.
    let mut hundredths: Vec<i64> = scores.iter().filter_map(|row| row.int("score_hundredths")).collect();
    hundredths.sort_unstable();
    assert_eq!(hundredths, [300, 300, 300, 400, 400, 400]);

    // How far goals got is said of six people. Of the one a manager has, it is not said at all.
    let all = figure(&world, "sub-sari", MetricKey::GoalCompletion, december())
        .await
        .unwrap();
    assert_eq!(all.reading, Reading::Rate(50.0));
    let team = figure(&world, "sub-eko", MetricKey::GoalCompletion, december())
        .await
        .unwrap();
    assert_eq!(team.reading, Reading::Hidden { below: 5 });
    // The tenant may ask for less, and a team of one is still too few.
    with_threshold(&world, 3).await;
    let again = figure(&world, "sub-eko", MetricKey::GoalCompletion, december())
        .await
        .unwrap();
    assert_eq!(again.reading, Reading::Hidden { below: 3 });
    assert_eq!(
        figure(&world, "sub-sari", MetricKey::GoalCompletion, december())
            .await
            .unwrap()
            .reading,
        Reading::Rate(50.0)
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn manager_sees_only_team_and_only_after_publication(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_performance(&world).await;

    // Hana answers to Eko. Before publication he is given their goals and not their score.
    let goals = rows(&world, "sub-eko", &PERFORMANCE_GOALS).await;
    assert_eq!(
        goals
            .iter()
            .filter_map(|row| row.int("employee_id"))
            .collect::<Vec<_>>(),
        [world.hana as i64]
    );
    assert!(rows(&world, "sub-eko", &PERFORMANCE_RESULTS).await.is_empty());
    assert!(rows(&world, "sub-tamu", &PERFORMANCE_GOALS).await.is_empty());

    publish(&world).await;
    let scores = rows(&world, "sub-eko", &PERFORMANCE_RESULTS).await;
    assert_eq!(
        scores
            .iter()
            .filter_map(|row| row.int("employee_id"))
            .collect::<Vec<_>>(),
        [world.hana as i64]
    );
    // The head of a department is given the department, which is not everyone.
    let department: std::collections::HashSet<i64> = rows(&world, "sub-dewi", &PERFORMANCE_RESULTS)
        .await
        .iter()
        .filter_map(|row| row.int("employee_id"))
        .collect();
    assert_eq!(
        department,
        [world.dewi, world.eko, world.fani].map(|id| id as i64).into()
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn goals_and_reviews_are_counted_and_not_read(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_performance(&world).await;

    // Three of six reached their goal. Of the reviews asked, six were sent; Iwan has left and what is not
    // sent of his is not waited for, so ten are asked, not twelve.
    assert_eq!(
        figure(&world, "sub-sari", MetricKey::GoalCompletion, december())
            .await
            .unwrap()
            .reading,
        Reading::Rate(50.0)
    );
    let reviews = figure(&world, "sub-sari", MetricKey::ReviewCompletion, december())
        .await
        .unwrap();
    assert_eq!(reviews.reading, Reading::Rate(60.0));
    assert_eq!(reviews.lineage.dataset, "performance.review_progress");

    // What is offered has no text a person wrote, and no score outside the dataset of scores.
    for spec in [&PERFORMANCE_GOALS, &PERFORMANCE_REVIEWS] {
        for field in spec.fields {
            for banned in [
                "note",
                "comment",
                "answer",
                "text",
                "score",
                "feedback",
                "potential",
                "box",
            ] {
                assert!(!field.name.contains(banned), "{} offers {}", spec.key, field.name);
            }
        }
        assert_eq!(spec.floor, Audience::Own);
    }
    assert_eq!(PERFORMANCE_RESULTS.class(), Sensitivity::Sensitive);
    assert_eq!(dataset("performance.results"), Some(&PERFORMANCE_RESULTS));
    assert_eq!(
        definition(MetricKey::GoalCompletion).dataset,
        "performance.goal_progress"
    );
}

fn goals_of(who: i64, status: &str, goals: i64, achieved: i64) -> Row {
    Row::new([
        ("employee_id", Value::Int(who)),
        ("number", Value::Text(format!("E-{who}"))),
        ("name", Value::Text(format!("Nama {who}"))),
        ("department", Value::Null),
        ("branch_id", Value::Null),
        ("branch", Value::Null),
        ("cycle_id", Value::Int(1)),
        ("cycle", Value::Text("Siklus".to_owned())),
        ("starts_on", Value::Date(day("2026-01-01"))),
        ("ends_on", Value::Date(day("2026-12-31"))),
        ("plan_status", Value::Text(status.to_owned())),
        ("goals", Value::Int(goals)),
        ("achieved", Value::Int(achieved)),
    ])
}

#[test]
fn only_goals_that_were_approved_are_asked_for_and_few_people_are_not_rated() {
    let compute = |rows: &[Row]| compute_metrics::compute(definition(MetricKey::GoalCompletion), rows, december(), 5);
    let five = |achieved: i64| {
        (1..=5)
            .map(|id| goals_of(id, "approved", 2, achieved))
            .collect::<Vec<_>>()
    };

    assert_eq!(compute(&five(1)), Ok(Reading::Rate(50.0)));
    // A plan still being written asks for nothing.
    let mut drafted = five(2);
    drafted.push(goals_of(6, "draft", 4, 0));
    assert_eq!(compute(&drafted), Ok(Reading::Rate(100.0)));
    // Four people are too few to say, as for every group of people.
    assert_eq!(compute(&five(1)[..4]), Ok(Reading::Hidden { below: 5 }));
    assert_eq!(compute(&[]), Ok(Reading::Rate(0.0)));
}
