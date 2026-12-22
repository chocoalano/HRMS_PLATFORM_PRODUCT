//! What happens when two people change the same thing at once, and what the daily job takes hold
//! of. A test has one connection and can't run two changes side by side, so the ports make the
//! other one at the very moment it would land; they also count what was locked.

use std::sync::Mutex;

use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use super::flow_tests::{School, assign, at, chapter, course, done, publish, school, written};
use crate::domains::lms::infrastructure::postgres_course_repository::PostgresCourseRepository;
use crate::domains::lms::infrastructure::postgres_enrollment_repository::PostgresEnrollmentRepository;
use crate::domains::lms::{
    AssignRefusal, AssignmentRule, Chapter, Course, CourseRefusal, CourseRepository, CourseSettings, CourseVersion,
    Enrollment, EnrollmentRepository, Finished, Learner, Lesson, LessonContent, LessonDraft, LessonEdit, LessonFile,
    LessonKind, NewEnrollment, Ports, Progress, RuleTarget, assign_courses, chase_learning, manage_content, ports,
    study,
};
use crate::domains::organization::OrganizationPorts;
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{leaves, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

/// Methods that are the real ones.
macro_rules! delegate {
    ($($name:ident($($arg:ident: $type:ty),*) -> $out:ty;)*) => {
        $(async fn $name(&self, $($arg: $type),*) -> laravel::Result<$out> {
            self.real.$name($($arg),*).await
        })*
    };
}

/// The enrolments, with what somebody else does to them at a chosen moment.
struct Enrollments {
    real: PostgresEnrollmentRepository,
    /// Completed while the study lock is waited for.
    completed_at_lock: Mutex<Option<u64>>,
    /// Taken back just before the completion is written.
    cancelled_at_completion: Mutex<bool>,
    study_locked: Mutex<u32>,
}

impl EnrollmentRepository for Enrollments {
    delegate! {
        rules(scope: TenantScope, course_id: u64) -> Vec<AssignmentRule>;
        all_rules(scope: TenantScope) -> Vec<AssignmentRule>;
        rule(scope: TenantScope, id: u64) -> Option<AssignmentRule>;
        add_rule(scope: TenantScope, course_id: u64, target: &RuleTarget, by: &str) -> u64;
        remove_rule(scope: TenantScope, id: u64) -> ();
        enrollment(scope: TenantScope, id: u64) -> Option<Enrollment>;
        of_course(scope: TenantScope, course_id: u64) -> Vec<Enrollment>;
        of_employee(scope: TenantScope, employee_id: u64) -> Vec<Enrollment>;
        all(scope: TenantScope) -> Vec<Enrollment>;
        enroll(scope: TenantScope, new: NewEnrollment) -> u64;
        reinstate(scope: TenantScope, id: u64, assigned_on: Date, due_on: Option<Date>, by: &str) -> ();
        cancel(scope: TenantScope, id: u64, on: Date) -> ();
        replace(scope: TenantScope, id: u64, to: u64, on: Date) -> ();
        grant_attempt(scope: TenantScope, id: u64) -> ();
        remind(scope: TenantScope, id: u64, on: Date) -> ();
        escalate(scope: TenantScope, id: u64, on: Date) -> ();
        progress(scope: TenantScope, enrollment_ids: &[u64]) -> Vec<Progress>;
        last_beat(scope: TenantScope, employee_id: u64) -> Option<Timestamp>;
        beat(scope: TenantScope, employee_id: u64, enrollment_id: u64, lesson_id: u64, seconds: u32, now: Timestamp, today: Date) -> u32;
        finish_lesson(scope: TenantScope, enrollment_id: u64, lesson_id: u64, on: Date) -> bool;
    }

    async fn lock_study(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        self.real.lock_study(scope, employee_id).await?;
        *self.study_locked.lock().unwrap() += 1;
        let finished = self.completed_at_lock.lock().unwrap().take();
        if let Some(id) = finished {
            self.real.complete(scope, id, tenancy::today()).await?;
        }

        Ok(())
    }

    async fn complete(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<bool> {
        let taken_back = std::mem::take(&mut *self.cancelled_at_completion.lock().unwrap());
        if taken_back {
            self.real.cancel(scope, id, on).await?;
        }

        self.real.complete(scope, id, on).await
    }
}

/// What another admin does while the course's lock is waited for.
enum Meanwhile {
    Replaced { lesson: u64, content: LessonContent },
    ChapterRemoved(u64),
}

struct Courses {
    real: PostgresCourseRepository,
    meanwhile: Mutex<Option<Meanwhile>>,
    locked: Mutex<u32>,
}

impl CourseRepository for Courses {
    delegate! {
        add(scope: TenantScope, settings: CourseSettings, by: &str, client_key: Option<&str>) -> Course;
        find(scope: TenantScope, id: u64) -> Option<Course>;
        list(scope: TenantScope) -> Vec<Course>;
        by_client_key(scope: TenantScope, by: &str, client_key: &str) -> Option<u64>;
        set_settings(scope: TenantScope, id: u64, settings: CourseSettings) -> ();
        set_archived(scope: TenantScope, id: u64, archived: bool) -> ();
        remove(scope: TenantScope, id: u64) -> ();
        add_version(scope: TenantScope, course_id: u64, number: u32, title: &str, description: &str) -> CourseVersion;
        version(scope: TenantScope, id: u64) -> Option<CourseVersion>;
        versions(scope: TenantScope, course_id: u64) -> Vec<CourseVersion>;
        all_versions(scope: TenantScope) -> Vec<CourseVersion>;
        describe_version(scope: TenantScope, id: u64, title: &str, description: &str) -> ();
        publish(scope: TenantScope, course_id: u64, version_id: u64, on: Date, by: &str) -> ();
        remove_version(scope: TenantScope, id: u64) -> ();
        chapters(scope: TenantScope, version_id: u64) -> Vec<Chapter>;
        chapter(scope: TenantScope, id: u64) -> Option<Chapter>;
        add_chapter(scope: TenantScope, version_id: u64, title: &str, position: u32) -> u64;
        rename_chapter(scope: TenantScope, id: u64, title: &str) -> ();
        place_chapter(scope: TenantScope, id: u64, position: u32) -> ();
        remove_chapter(scope: TenantScope, id: u64) -> ();
        lessons(scope: TenantScope, version_id: u64) -> Vec<Lesson>;
        lesson(scope: TenantScope, id: u64) -> Option<Lesson>;
        lesson_counts(scope: TenantScope, version_ids: &[u64]) -> Vec<(u64, u32)>;
        add_lesson(scope: TenantScope, version_id: u64, chapter_id: u64, kind: LessonKind, title: &str, position: u32, content: &LessonContent) -> u64;
        update_lesson(scope: TenantScope, id: u64, title: &str, content: &LessonContent) -> ();
        place_lesson(scope: TenantScope, id: u64, position: u32) -> ();
        remove_lesson(scope: TenantScope, id: u64) -> ();
        file_in_use(scope: TenantScope, path: &str) -> bool;
    }

    async fn lock(&self, scope: TenantScope, course_id: u64) -> laravel::Result<()> {
        self.real.lock(scope, course_id).await?;
        *self.locked.lock().unwrap() += 1;
        let meanwhile = self.meanwhile.lock().unwrap().take();
        match meanwhile {
            Some(Meanwhile::Replaced { lesson, content }) => {
                let title = self.real.lesson(scope, lesson).await?.expect("the lesson").title;
                self.real.update_lesson(scope, lesson, &title, &content).await?;
            }
            Some(Meanwhile::ChapterRemoved(chapter)) => self.real.remove_chapter(scope, chapter).await?,
            None => {}
        }

        Ok(())
    }
}

/// The real ports, but for those doubled here.
struct Meddled<P: Ports> {
    real: P,
    courses: Courses,
    enrollments: Enrollments,
}

impl<P: Ports> Ports for Meddled<P> {
    type Courses = Courses;
    type Enrollments = Enrollments;
    type Quizzes = P::Quizzes;
    type Certificates = P::Certificates;
    type Shelf = P::Shelf;
    type Team = P::Team;
    type Journal = P::Journal;

    fn courses(&self) -> &Self::Courses {
        &self.courses
    }

    fn enrollments(&self) -> &Self::Enrollments {
        &self.enrollments
    }

    fn quizzes(&self) -> &Self::Quizzes {
        self.real.quizzes()
    }

    fn certificates(&self) -> &Self::Certificates {
        self.real.certificates()
    }

    fn shelf(&self) -> &Self::Shelf {
        self.real.shelf()
    }

    fn team(&self) -> &Self::Team {
        self.real.team()
    }

    fn journal(&self) -> &Self::Journal {
        self.real.journal()
    }

    fn organization(&self) -> &OrganizationPorts {
        self.real.organization()
    }
}

fn meddled() -> Meddled<impl Ports> {
    Meddled {
        real: ports(),
        courses: Courses {
            real: PostgresCourseRepository,
            meanwhile: Mutex::new(None),
            locked: Mutex::new(0),
        },
        enrollments: Enrollments {
            real: PostgresEnrollmentRepository,
            completed_at_lock: Mutex::new(None),
            cancelled_at_completion: Mutex::new(false),
            study_locked: Mutex::new(0),
        },
    }
}

async fn account(sub: &str) -> User {
    User::first_where(User::sub.eq(sub)).await.unwrap().unwrap()
}

/// A published course of one text lesson that Budi is assigned and has opened.
struct Opened {
    school: School,
    tenant: Tenant,
    course: u64,
    enrollment: u64,
    lesson: u64,
}

async fn opened(app: &Application, platform: &FakePlatform) -> Opened {
    let school = school(app, platform).await;
    let course = course(app, &school, "Balapan").await;
    let only = chapter(app, &school, course, "Bab").await;
    written(app, &school, only, "Materi").await;
    publish(app, &school, course).await;
    assign(app, &school, course, school.budi_id).await;
    let tenant = tenant().await;
    let (enrollment, lesson) = in_tenant("maju-jaya", async || {
        let ports = ports();
        let scope = TenantScope::of(&tenant);
        let enrollment = ports.enrollments().of_course(scope, course).await.unwrap().remove(0);
        let lessons = ports.courses().lessons(scope, enrollment.version_id).await.unwrap();

        (enrollment.id, lessons[0].id)
    })
    .await;
    let beat = format!("/lms/learning/{enrollment}/lessons/{lesson}/heartbeats");
    school.budi.post(app, &beat, json!({})).await.assert_ok();

    Opened {
        school,
        tenant,
        course,
        enrollment,
        lesson,
    }
}

async fn row(opened: &Opened) -> Enrollment {
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&opened.tenant);
        ports()
            .enrollments()
            .enrollment(scope, opened.enrollment)
            .await
            .unwrap()
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_course_finished_while_it_is_being_taken_back_stays_finished(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(finished_while_cancelled(&app, &platform)).await;
}

async fn finished_while_cancelled(app: &Application, platform: &FakePlatform) {
    let opened = opened(app, platform).await;
    let sari = account("sub-sari").await;
    let ports = meddled();
    *ports.enrollments.completed_at_lock.lock().unwrap() = Some(opened.enrollment);

    let answer = in_tenant("maju-jaya", async || {
        assign_courses::cancel(&ports, &opened.tenant, &sari, opened.enrollment)
            .await
            .unwrap()
    })
    .await;

    assert_eq!(answer, Err(AssignRefusal::Completed));
    assert_eq!(row(&opened).await.cancelled_on, None);
}

#[laravel::test(app = create)]
async fn a_course_taken_back_while_it_is_being_finished_gives_no_certificate(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(cancelled_while_finished(&app, &platform)).await;
}

async fn cancelled_while_finished(app: &Application, platform: &FakePlatform) {
    let opened = opened(app, platform).await;
    let budi = account("sub-budi").await;
    let learner = Learner {
        employee_id: Some(opened.school.budi_id),
        manages: false,
    };
    let ports = meddled();
    *ports.enrollments.cancelled_at_completion.lock().unwrap() = true;

    let (finished, certificates) = in_tenant("maju-jaya", async || {
        let finished = study::finish(
            &ports,
            &opened.tenant,
            &budi,
            &learner,
            opened.enrollment,
            opened.lesson,
        )
        .await
        .unwrap()
        .unwrap();
        let certificates =
            crate::domains::lms::certify::mine(&ports, TenantScope::of(&opened.tenant), opened.school.budi_id)
                .await
                .unwrap();

        (finished, certificates.len())
    })
    .await;

    let held = row(&opened).await;
    assert!(held.cancelled_on.is_some());
    assert_eq!(held.completed_on, None);
    assert_eq!(certificates, 0);
    assert_eq!(finished, Finished::Lesson);
}

/// A draft with one chapter and in it a PDF lesson whose file is at `old`.
struct Draft {
    tenant: Tenant,
    chapter: u64,
    lesson: u64,
}

const OLD: &str = "tenants/race/lms/old";
const NEW: &str = "tenants/race/lms/new";

fn pdf_at(path: &str) -> LessonContent {
    LessonContent {
        body: None,
        url: None,
        file: Some(LessonFile {
            path: path.to_owned(),
            name: "sop.pdf".to_owned(),
            mime: "application/pdf".to_owned(),
            size: 4,
        }),
    }
}

async fn draft(app: &Application, platform: &FakePlatform) -> Draft {
    let school = school(app, platform).await;
    let course = course(app, &school, "Draf").await;
    let only = chapter(app, &school, course, "Bab").await;
    let tenant = tenant().await;
    let lesson = in_tenant("maju-jaya", async || {
        let ports = ports();
        let scope = TenantScope::of(&tenant);
        let version = ports.courses().versions(scope, course).await.unwrap()[0].id;

        ports
            .courses()
            .add_lesson(scope, version, only, LessonKind::Pdf, "SOP", 1, &pdf_at(OLD))
            .await
            .unwrap()
    })
    .await;

    Draft {
        tenant,
        chapter: only,
        lesson,
    }
}

#[laravel::test(app = create)]
async fn a_new_title_does_not_bring_back_a_replaced_file(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(edited_while_replaced(&app, &platform)).await;
}

async fn edited_while_replaced(app: &Application, platform: &FakePlatform) {
    let draft = draft(app, platform).await;
    let sari = account("sub-sari").await;
    let ports = meddled();
    *ports.courses.meanwhile.lock().unwrap() = Some(Meanwhile::Replaced {
        lesson: draft.lesson,
        content: pdf_at(NEW),
    });
    let edit = LessonEdit {
        title: "SOP baru".to_owned(),
        body: None,
        url: None,
    };

    let lesson = in_tenant("maju-jaya", async || {
        manage_content::edit_lesson(&ports, &draft.tenant, &sari, draft.lesson, edit)
            .await
            .unwrap()
            .unwrap();
        let scope = TenantScope::of(&draft.tenant);

        ports.courses().lesson(scope, draft.lesson).await.unwrap().unwrap()
    })
    .await;

    assert_eq!(lesson.title, "SOP baru");
    assert_eq!(lesson.content, pdf_at(NEW));
}

#[laravel::test(app = create)]
async fn removing_a_lesson_lets_go_of_the_file_it_holds_by_then(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(removed_while_replaced(&app, &platform)).await;
}

async fn removed_while_replaced(app: &Application, platform: &FakePlatform) {
    let draft = draft(app, platform).await;
    let sari = account("sub-sari").await;
    storage::disk("local").unwrap().put(NEW, "%PDF").await.unwrap();
    let ports = meddled();
    *ports.courses.meanwhile.lock().unwrap() = Some(Meanwhile::Replaced {
        lesson: draft.lesson,
        content: pdf_at(NEW),
    });

    in_tenant("maju-jaya", async || {
        manage_content::remove_lesson(&ports, &draft.tenant, &sari, draft.lesson)
            .await
            .unwrap()
            .unwrap();
    })
    .await;

    assert!(!storage::disk("local").unwrap().exists(NEW).await.unwrap());
}

#[laravel::test(app = create)]
async fn a_lesson_is_not_added_to_a_chapter_removed_meanwhile(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    Box::pin(added_to_removed(&app, &platform)).await;
}

async fn added_to_removed(app: &Application, platform: &FakePlatform) {
    let draft = draft(app, platform).await;
    let sari = account("sub-sari").await;
    let ports = meddled();
    *ports.courses.meanwhile.lock().unwrap() = Some(Meanwhile::ChapterRemoved(draft.chapter));
    let lesson = LessonDraft {
        kind: LessonKind::Text,
        title: "Yatim".to_owned(),
        body: Some("Isi".to_owned()),
        url: None,
        file: None,
    };

    let answer = in_tenant("maju-jaya", async || {
        manage_content::add_lesson(&ports, &draft.tenant, &sari, draft.chapter, lesson)
            .await
            .unwrap()
    })
    .await;

    assert_eq!(answer, Err(CourseRefusal::Unknown));
}

#[laravel::test(app = create)]
async fn the_daily_job_takes_hold_only_of_what_it_has_something_to_do_with(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let _disk = storage::fake("local").unwrap();

    Box::pin(daily_work(&app, &platform)).await;
}

/// One run: what it did, and how many times it locked a person's study and a course.
async fn run(tenant: &Tenant) -> ([u32; 3], [u32; 2]) {
    let ports = meddled();
    let done = in_tenant("maju-jaya", async || chase_learning::run(&ports, tenant).await.unwrap()).await;
    let locks = [
        *ports.enrollments.study_locked.lock().unwrap(),
        *ports.courses.locked.lock().unwrap(),
    ];

    ([done.renewed, done.reminded, done.escalated], locks)
}

async fn daily_work(app: &Application, platform: &FakePlatform) {
    const DAY: i64 = 86_400;
    let opened = opened(app, platform).await;
    // Budi finishes with a certificate for a year; Citra has two days for the same course.
    in_tenant("maju-jaya", async || {
        let settings = CourseSettings {
            mandatory: false,
            due_days: None,
            certificate: true,
            validity_months: Some(12),
            renew_days: 30,
        };
        let scope = TenantScope::of(&opened.tenant);
        ports()
            .courses()
            .set_settings(scope, opened.course, settings)
            .await
            .unwrap();
    })
    .await;
    let lesson = format!(
        "/lms/learning/{}/lessons/{}/completion",
        opened.enrollment, opened.lesson
    );
    done(app, &opened.school.budi, &lesson, json!({})).await;
    done(
        app,
        &opened.school.hr,
        &format!("/lms/courses/{}/enrollments", opened.course),
        json!({ "employee_ids": [opened.school.citra_id], "due_on": "2026-12-16" }),
    )
    .await;

    let nothing = ([0, 0, 0], [0, 0]);
    assert_eq!(run(&opened.tenant).await, nothing);
    at(app, DAY);
    assert_eq!(run(&opened.tenant).await, ([0, 1, 0], [1, 0]));
    assert_eq!(run(&opened.tenant).await, nothing);
    at(app, 3 * DAY);
    assert_eq!(run(&opened.tenant).await, ([0, 0, 1], [1, 0]));
    assert_eq!(run(&opened.tenant).await, nothing);

    // Nobody is assigned again who has left, however long their certificate has been running out.
    at(app, 350 * DAY);
    leaves(opened.school.budi_id).await;
    assert_eq!(run(&opened.tenant).await, nothing);
}
