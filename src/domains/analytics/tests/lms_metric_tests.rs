//! The learning metrics: courses finished of those that fell due, and the hours studied, which are the
//! learning report's own, from the same enrolments.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::audience_tests::{World, day, user, world};
use super::metric_tests::{december, figure};
use crate::domains::analytics::{
    AnalyticsRefusal, Audience, FeedQuery, LMS_ENROLLMENTS, MetricKey, Period, Reading, Row, Sensitivity, Value,
    compute_metrics, dataset, definition, ports, read_dataset,
};
use crate::domains::lms::{
    CourseRepository as _, CourseSettings, EnrollmentRepository as _, LessonContent, LessonKind, NewEnrollment,
    Ports as _, Source, report_learning,
};
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::{in_tenant, platform};

fn at(text: &str) -> Timestamp {
    format!("{text}T05:00:00Z").parse().unwrap()
}

/// A course of two lessons. Dewi finished it on the 5th (due the 20th) and Fani on the 8th (due the
/// 30th); Eko did not and it was due on the 10th; Hana's is due on the last day; Gita's is due in
/// January. Dewi studied 30 minutes on 20 November and an hour on 5 December, and Eko a quarter of an
/// hour on the 6th.
pub(super) async fn seed_lms(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        let ports = crate::domains::lms::ports();
        let (courses, enrollments) = (ports.courses(), ports.enrollments());
        let settings = CourseSettings {
            mandatory: true,
            due_days: None,
            certificate: false,
            validity_months: None,
            renew_days: 30,
        };
        let course = courses.add(scope, settings, "sub-sari", None).await.unwrap();
        let version = courses
            .add_version(scope, course.id, 1, "Keselamatan Kerja", "")
            .await
            .unwrap();
        let chapter = courses.add_chapter(scope, version.id, "Bab", 1).await.unwrap();
        let content = LessonContent {
            body: Some("Isi".to_owned()),
            url: None,
            file: None,
        };
        let mut lessons = Vec::new();
        for (position, title) in [(1, "Materi satu"), (2, "Materi dua")] {
            lessons.push(
                courses
                    .add_lesson(scope, version.id, chapter, LessonKind::Text, title, position, &content)
                    .await
                    .unwrap(),
            );
        }
        let mut given = Vec::new();
        for (who, due) in [
            (world.dewi, "2026-12-20"),
            (world.eko, "2026-12-10"),
            (world.fani, "2026-12-30"),
            (world.gita, "2027-01-15"),
            (world.hana, "2026-12-31"),
        ] {
            let id = enrollments
                .enroll(
                    scope,
                    NewEnrollment {
                        course_id: course.id,
                        version_id: version.id,
                        employee_id: who,
                        round: 1,
                        source: Source::Manual,
                        assigned_on: day("2026-11-15"),
                        due_on: Some(day(due)),
                        assigned_by_sub: None,
                    },
                )
                .await
                .unwrap();
            given.push((who, id));
        }
        let of = |who: u64| given.iter().find(|one| one.0 == who).unwrap().1;
        for (who, lesson, seconds, when) in [
            (world.dewi, lessons[0], 1800, "2026-11-20"),
            (world.dewi, lessons[1], 3600, "2026-12-05"),
            (world.eko, lessons[0], 900, "2026-12-06"),
        ] {
            enrollments
                .beat(scope, who, of(who), lesson, seconds, at(when), day(when))
                .await
                .unwrap();
        }
        enrollments
            .complete(scope, of(world.dewi), day("2026-12-05"))
            .await
            .unwrap();
        enrollments
            .complete(scope, of(world.fani), day("2026-12-08"))
            .await
            .unwrap();
    })
    .await;
}

fn year() -> Period {
    Period {
        from: day("2026-01-01"),
        to: day("2026-12-31"),
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn learning_hours_match_report_learning(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_lms(&world).await;
    let scope = TenantScope::of(&world.tenant);

    let report = in_tenant("maju-jaya", async || {
        let company = report_learning::Audience {
            company: true,
            team: Vec::new(),
        };
        report_learning::report(&crate::domains::lms::ports(), scope, &company)
            .await
            .unwrap()
    })
    .await;
    let seconds: u64 = report.people.iter().map(|one| one.seconds).sum();
    assert_eq!(seconds, 1800 + 3600 + 900);

    // Over the year, what the report adds up; in December, what was studied in December.
    let all = figure(&world, "sub-sari", MetricKey::LearningHours, year())
        .await
        .unwrap();
    assert_eq!(
        all.reading,
        Reading::Hours((seconds as f64 / 3600.0 * 100.0).round() / 100.0)
    );
    let month = figure(&world, "sub-sari", MetricKey::LearningHours, december())
        .await
        .unwrap();
    assert_eq!(month.reading, Reading::Hours(1.25));
    assert_eq!(month.lineage.dataset, "lms.enrollments");
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn courses_are_finished_of_those_that_fell_due_or_were_finished_in_the_period(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_lms(&world).await;

    // December: Dewi and Fani finished; Eko's fell due and was not; Hana's falls due on the 31st and was
    // not. Gita's is due in January and is not asked yet.
    let december_rate = figure(&world, "sub-sari", MetricKey::CourseCompletionRate, december())
        .await
        .unwrap();
    assert_eq!(december_rate.reading, Reading::Rate(50.0));
    let january = Period {
        from: day("2027-01-01"),
        to: day("2027-01-31"),
    };
    assert_eq!(
        figure(&world, "sub-sari", MetricKey::CourseCompletionRate, january)
            .await
            .unwrap()
            .reading,
        Reading::Rate(0.0)
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn lms_enrollments_isolation(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_lms(&world).await;

    let read = |sub: &'static str| {
        let world = &world;
        async move {
            let user = user(sub).await;
            in_tenant("maju-jaya", async || {
                read_dataset::run(
                    &ports(),
                    &world.tenant,
                    &user,
                    &LMS_ENROLLMENTS,
                    &FeedQuery::new(december()),
                )
                .await
            })
            .await
            .unwrap()
            .unwrap()
            .rows
        }
    };
    let ids = |rows: &[Row]| {
        rows.iter()
            .filter_map(|row| row.int("employee_id"))
            .collect::<std::collections::BTreeSet<_>>()
    };

    assert_eq!(ids(&read("sub-sari").await).len(), 5);
    // A manager is given those who answer to them, and the head of a department theirs.
    assert_eq!(ids(&read("sub-eko").await), [world.hana as i64].into());
    assert_eq!(
        ids(&read("sub-dewi").await),
        [world.dewi, world.eko, world.fani].map(|id| id as i64).into()
    );
    assert!(read("sub-tamu").await.is_empty());
    // The metrics are the team's at the narrowest.
    assert_eq!(
        figure(&world, "sub-tamu", MetricKey::LearningHours, december())
            .await
            .map(|one| one.reading),
        Err(AnalyticsRefusal::BeyondScope)
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn lms_rows_hold_no_answers_certificates_or_content(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_lms(&world).await;

    for field in LMS_ENROLLMENTS.fields {
        for banned in ["serial", "answer", "certificate", "body", "content", "url", "file"] {
            assert!(!field.name.contains(banned), "offers {}", field.name);
        }
    }
    assert!(LMS_ENROLLMENTS.class() < Sensitivity::Sensitive);
    assert_eq!(LMS_ENROLLMENTS.floor, Audience::Own);
    assert_eq!(dataset("lms.enrollments"), Some(&LMS_ENROLLMENTS));
    assert_eq!(definition(MetricKey::CourseCompletionRate).dataset, "lms.enrollments");
}

fn enrollment(who: i64, due: &str, done: Option<&str>, left: bool, seconds: i64) -> Row {
    let date = |text: &str| Value::Date(day(text));
    Row::new([
        ("employee_id", Value::Int(who)),
        ("number", Value::Text(format!("E-{who}"))),
        ("name", Value::Text(format!("Nama {who}"))),
        ("department", Value::Null),
        ("branch_id", Value::Null),
        ("branch", Value::Null),
        ("course_id", Value::Int(1)),
        ("course", Value::Text("Kursus".to_owned())),
        ("assigned_on", date("2026-11-01")),
        ("due_on", date(due)),
        ("completed_on", done.map_or(Value::Null, date)),
        ("status", Value::Text("not_started".to_owned())),
        ("left", Value::Bool(left)),
        ("seconds", Value::Int(seconds)),
        ("score", Value::Null),
        ("attempts", Value::Int(0)),
    ])
}

#[test]
fn someone_who_left_is_not_asked_and_one_finished_after_the_period_is_not_finished_in_it() {
    let rate =
        |rows: &[Row]| compute_metrics::compute(definition(MetricKey::CourseCompletionRate), rows, december(), 5);

    // Due in December, finished on the 5th, not finished, finished in January, and one who left.
    let rows = [
        enrollment(1, "2026-12-10", Some("2026-12-05"), false, 0),
        enrollment(2, "2026-12-10", None, false, 0),
        enrollment(3, "2026-12-20", Some("2027-01-05"), false, 0),
        enrollment(4, "2026-12-10", None, true, 0),
    ];
    assert_eq!(rate(&rows), Ok(Reading::Rate(33.3)));
    // Finished early for a due date in a later month is a course finished in the month.
    assert_eq!(
        rate(&[enrollment(1, "2027-02-10", Some("2026-12-05"), false, 0)]),
        Ok(Reading::Rate(100.0))
    );
    assert_eq!(rate(&[]), Ok(Reading::Rate(0.0)));
}

#[test]
fn hours_are_seconds_over_3600_to_two_decimals() {
    let hours = |rows: &[Row]| compute_metrics::compute(definition(MetricKey::LearningHours), rows, december(), 5);

    assert_eq!(
        hours(&[enrollment(1, "2026-12-10", None, false, 5400)]),
        Ok(Reading::Hours(1.5))
    );
    assert_eq!(
        hours(&[enrollment(1, "2026-12-10", None, false, 1000)]),
        Ok(Reading::Hours(0.28))
    );
    assert_eq!(hours(&[]), Ok(Reading::Hours(0.0)));
}
