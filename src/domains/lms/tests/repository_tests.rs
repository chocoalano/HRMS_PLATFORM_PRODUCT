//! What the repositories keep: nothing is read or changed for another tenant's scope, a lesson is
//! opened once, and it is completed only when it was.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use crate::domains::lms::{
    AttemptStatus, CertificateRepository as _, Closing, CourseRepository as _, CourseSettings,
    EnrollmentRepository as _, LessonContent, LessonKind, NewAttempt, NewCertificate, NewEnrollment, Ports as _,
    QuestionContent, QuestionKind, QuizRepository as _, QuizSettings, Source, ports,
};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, SELF, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

#[laravel::test(app = create)]
async fn another_scope_sees_nothing_and_progress_is_one_row_to_a_lesson(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    Person::with(&app, &platform, "sub-sari", &SELF).await;
    let tenant: Tenant = tenant().await;

    in_tenant("maju-jaya", async || {
        let ports = ports();
        let (courses, enrollments) = (ports.courses(), ports.enrollments());
        let scope = TenantScope::of(&tenant);
        let other = TenantScope::of(&Tenant {
            id: tenant.id + 1000,
            ..tenant.clone()
        });
        let settings = CourseSettings {
            mandatory: false,
            due_days: None,
            certificate: true,
            validity_months: Some(12),
            renew_days: 30,
        };
        let course = courses.add(scope, settings, "sub-sari", None).await.unwrap();
        let version = courses.add_version(scope, course.id, 1, "Judul", "").await.unwrap();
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
        let day = "2026-12-14".parse().unwrap();
        let enrollment = enrollments
            .enroll(
                scope,
                NewEnrollment {
                    course_id: course.id,
                    version_id: version.id,
                    employee_id: 7,
                    round: 1,
                    source: Source::Manual,
                    assigned_on: day,
                    due_on: None,
                    assigned_by_sub: None,
                },
            )
            .await
            .unwrap();

        assert!(courses.find(other, course.id).await.unwrap().is_none());
        assert!(courses.lesson(other, lesson).await.unwrap().is_none());
        assert!(courses.lessons(other, version.id).await.unwrap().is_empty());
        assert!(enrollments.enrollment(other, enrollment).await.unwrap().is_none());
        assert!(enrollments.of_employee(other, 7).await.unwrap().is_empty());
        courses.remove(other, course.id).await.unwrap();
        enrollments.cancel(other, enrollment, day).await.unwrap();
        assert!(courses.find(scope, course.id).await.unwrap().is_some());
        let kept = enrollments.enrollment(scope, enrollment).await.unwrap().unwrap();
        assert_eq!(kept.cancelled_on, None);

        assert!(!enrollments.finish_lesson(scope, enrollment, lesson, day).await.unwrap());
        let now: Timestamp = "2026-12-14T02:00:00Z".parse().unwrap();
        for (seconds, total) in [(0, 0), (30, 30), (15, 45)] {
            let held = enrollments
                .beat(scope, 7, enrollment, lesson, seconds, now, day)
                .await
                .unwrap();
            assert_eq!(held, total);
        }
        assert_eq!(enrollments.progress(scope, &[enrollment]).await.unwrap().len(), 1);
        assert!(enrollments.progress(other, &[enrollment]).await.unwrap().is_empty());
        assert_eq!(enrollments.last_beat(scope, 7).await.unwrap(), Some(now));
        assert_eq!(enrollments.last_beat(scope, 8).await.unwrap(), None);
        assert!(enrollments.finish_lesson(scope, enrollment, lesson, day).await.unwrap());

        // Nothing completes what was taken back.
        enrollments.cancel(scope, enrollment, day).await.unwrap();
        enrollments.complete(scope, enrollment, day).await.unwrap();
        let kept = enrollments.enrollment(scope, enrollment).await.unwrap().unwrap();
        assert_eq!(kept.completed_on, None);

        let (quizzes, certificates) = (ports.quizzes(), ports.certificates());
        let content = QuestionContent {
            kind: QuestionKind::Choice,
            topic: String::new(),
            text: "Soal".to_owned(),
            options: vec!["a".to_owned(), "b".to_owned()],
            correct: 1,
        };
        let question = quizzes
            .add_question(scope, &content, "sub-sari", Some("k"))
            .await
            .unwrap();
        let quiz = QuizSettings {
            pass_score: 70,
            time_limit_minutes: None,
            max_attempts: 2,
            draw: None,
        };
        quizzes.save_quiz(scope, version.id, quiz, &[question]).await.unwrap();
        quizzes
            .add_item(scope, version.id, question, &content, 1)
            .await
            .unwrap();
        let attempt = quizzes
            .add_attempt(
                scope,
                NewAttempt {
                    enrollment_id: enrollment,
                    employee_id: 7,
                    version_id: version.id,
                    number: 1,
                    started_at: now,
                    deadline_at: None,
                    presented: Vec::new(),
                },
            )
            .await
            .unwrap();
        let certificate = certificates
            .add(
                scope,
                NewCertificate {
                    serial: "ABCD-EFGH-IJKL-MNOP".to_owned(),
                    enrollment_id: enrollment,
                    course_id: course.id,
                    version_id: version.id,
                    employee_id: 7,
                    employee_name: "Budi".to_owned(),
                    employee_number: "E-1".to_owned(),
                    course_title: "Judul".to_owned(),
                    version_number: 1,
                    score: None,
                    issued_on: day,
                    expires_on: Some(day),
                },
            )
            .await
            .unwrap();

        assert!(quizzes.questions(other).await.unwrap().is_empty());
        assert!(quizzes.question(other, question).await.unwrap().is_none());
        assert_eq!(
            quizzes.question_by_client_key(other, "sub-sari", "k").await.unwrap(),
            None
        );
        assert!(quizzes.quiz(other, version.id).await.unwrap().is_none());
        assert!(quizzes.items(other, version.id).await.unwrap().is_empty());
        assert!(quizzes.attempts(other, &[enrollment]).await.unwrap().is_empty());
        assert!(quizzes.attempt(other, attempt).await.unwrap().is_none());
        assert!(quizzes.open_attempts(other).await.unwrap().is_empty());
        quizzes.set_question_archived(other, question, true).await.unwrap();
        quizzes.remove_quiz(other, version.id).await.unwrap();
        let closing = Closing {
            status: AttemptStatus::Expired,
            at: now,
            answers: Vec::new(),
            correct: 0,
            passed: false,
        };
        assert!(!quizzes.close_attempt(other, attempt, &closing).await.unwrap());
        assert!(!quizzes.question(scope, question).await.unwrap().unwrap().archived);
        assert!(quizzes.quiz(scope, version.id).await.unwrap().is_some());

        assert!(certificates.find(other, certificate).await.unwrap().is_none());
        assert!(
            certificates
                .by_serial(other, "ABCD-EFGH-IJKL-MNOP")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            certificates
                .of_enrollments(other, &[enrollment])
                .await
                .unwrap()
                .is_empty()
        );
        assert!(certificates.of_employee(other, 7).await.unwrap().is_empty());
        assert!(certificates.all(other).await.unwrap().is_empty());
        assert!(certificates.to_renew(other).await.unwrap().is_empty());
        certificates.renewed(other, certificate, day).await.unwrap();
        assert_eq!(certificates.to_renew(scope).await.unwrap().len(), 1);
    })
    .await;
}

/// One query takes 65,535 parameters; a company's enrolments, all rounds of them, can be more.
#[laravel::test(app = create)]
async fn reports_read_more_enrollments_than_one_query_can_name(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    Person::with(&app, &platform, "sub-sari", &SELF).await;
    let tenant: Tenant = tenant().await;

    in_tenant("maju-jaya", async || {
        let ports = ports();
        let (enrollments, quizzes, certificates) = (ports.enrollments(), ports.quizzes(), ports.certificates());
        let scope = TenantScope::of(&tenant);
        let day = "2026-12-14".parse().unwrap();
        let now: Timestamp = "2026-12-14T02:00:00Z".parse().unwrap();
        // Far apart in the list, so that they are read by different queries.
        let (first, last) = (1_u64, 70_000_u64);
        for (enrollment, number) in [(last, 1), (first, 2)] {
            enrollments.beat(scope, 7, enrollment, 1, 30, now, day).await.unwrap();
            quizzes
                .add_attempt(
                    scope,
                    NewAttempt {
                        enrollment_id: enrollment,
                        employee_id: 7,
                        version_id: 1,
                        number,
                        started_at: now,
                        deadline_at: None,
                        presented: Vec::new(),
                    },
                )
                .await
                .unwrap();
            certificates
                .add(
                    scope,
                    NewCertificate {
                        serial: format!("ABCD-EFGH-IJKL-000{number}"),
                        enrollment_id: enrollment,
                        course_id: 1,
                        version_id: 1,
                        employee_id: 7,
                        employee_name: "Budi".to_owned(),
                        employee_number: "E-1".to_owned(),
                        course_title: "Judul".to_owned(),
                        version_number: 1,
                        score: None,
                        issued_on: day,
                        expires_on: None,
                    },
                )
                .await
                .unwrap();
        }
        let ids: Vec<u64> = (first..=last).collect();

        let progress = enrollments.progress(scope, &ids).await.unwrap();
        let read: Vec<u64> = progress.iter().map(|one| one.enrollment_id).collect();
        assert_eq!(read, [last, first], "in the order they were kept");
        let attempts = quizzes.attempts(scope, &ids).await.unwrap();
        let read: Vec<u32> = attempts.iter().map(|one| one.number).collect();
        assert_eq!(read, [1, 2], "the first first");
        assert_eq!(certificates.of_enrollments(scope, &ids).await.unwrap().len(), 2);
    })
    .await;
}
