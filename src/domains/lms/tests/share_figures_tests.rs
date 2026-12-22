//! What learning gives those who count the workforce: the learning report's own count, by person and
//! course, and only of those the request may see.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::lms::{
    CourseRepository as _, CourseSettings, EnrollmentRepository as _, LessonContent, LessonKind, NewEnrollment,
    Ports as _, Source, ports, report_learning, share_figures,
};
use crate::shared::tenancy::{TenantScope, branch_access};
use crate::testing::fixtures::workforce::{employee, leaves, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

fn day(text: &str) -> laravel::time::civil::Date {
    text.parse().unwrap()
}

#[laravel::test(app = create)]
async fn the_rows_are_the_learning_reports_count_and_only_of_those_the_request_reaches(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    crate::testing::fixtures::workforce::Person::with(
        &app,
        &platform,
        "sub-sari",
        &crate::testing::fixtures::workforce::SELF,
    )
    .await;
    let budi = employee("E-1", "Budi Santoso", "2024-03-01", None).await;
    let siti = employee("E-2", "Siti Rahma", "2024-03-01", None).await;
    let gone = employee("E-3", "Gani Pergi", "2024-03-01", None).await;
    leaves(gone).await;
    let scope = TenantScope::of(&tenant().await);

    in_tenant("maju-jaya", async || {
        let ports = ports();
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
            .add_version(scope, course.id, 1, "Keselamatan", "")
            .await
            .unwrap();
        let chapter = courses.add_chapter(scope, version.id, "Bab", 1).await.unwrap();
        let content = LessonContent {
            body: Some("Isi".to_owned()),
            url: None,
            file: None,
        };
        let lesson = courses
            .add_lesson(scope, version.id, chapter, LessonKind::Text, "Materi", 1, &content)
            .await
            .unwrap();
        let mut given = Vec::new();
        for (who, due) in [(budi, "2026-12-10"), (siti, "2027-02-01"), (gone, "2026-12-10")] {
            let id = enrollments
                .enroll(
                    scope,
                    NewEnrollment {
                        course_id: course.id,
                        version_id: version.id,
                        employee_id: who,
                        round: 1,
                        source: Source::Manual,
                        assigned_on: day("2026-12-01"),
                        due_on: Some(day(due)),
                        assigned_by_sub: None,
                    },
                )
                .await
                .unwrap();
            given.push(id);
        }
        let now: Timestamp = "2026-12-12T05:00:00Z".parse().unwrap();
        enrollments
            .beat(scope, budi, given[0], lesson, 600, now, day("2026-12-12"))
            .await
            .unwrap();
        enrollments
            .beat(scope, siti, given[1], lesson, 300, now, day("2026-12-12"))
            .await
            .unwrap();
        enrollments.complete(scope, given[1], day("2026-12-13")).await.unwrap();

        let rows = share_figures::enrollments(&ports, scope, day("2026-12-01"), day("2026-12-31"))
            .await
            .unwrap();
        let report = report_learning::report(
            &ports,
            scope,
            &report_learning::Audience {
                company: true,
                team: Vec::new(),
            },
        )
        .await
        .unwrap();
        let of = |who: u64| rows.iter().find(|row| row.employee_id == who).unwrap();

        assert_eq!(rows.len(), 3);
        // Time studied is the report's, person by person.
        for person in &report.people {
            assert_eq!(of(person.employee_id).seconds, person.seconds, "{}", person.name);
        }
        // Where each stands today: late, done, and one who left is not late though it was due.
        assert_eq!((of(budi).status, of(budi).left), ("overdue", false));
        assert_eq!(
            (of(siti).status, of(siti).completed_on),
            ("done", Some(day("2026-12-13")))
        );
        assert_eq!((of(gone).status, of(gone).left), ("not_started", true));
        // Time outside the period is not in it.
        let january = share_figures::enrollments(&ports, scope, day("2027-01-01"), day("2027-01-31"))
            .await
            .unwrap();
        assert!(january.iter().all(|row| row.seconds == 0));

        // A request that reaches only Budi is given only Budi.
        let seen: HashSet<u64> = [budi].into();
        let limited = branch_access::within(Some(Arc::new(seen)), async {
            share_figures::enrollments(&ports, scope, day("2026-12-01"), day("2026-12-31"))
                .await
                .unwrap()
        })
        .await;
        assert_eq!(limited.iter().map(|row| row.employee_id).collect::<Vec<_>>(), [budi]);
    })
    .await;
}
