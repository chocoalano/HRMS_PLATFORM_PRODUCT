//! What a person does with what they are assigned: their list, the lessons of the version they are
//! enrolled on, the files of those lessons, the time they study, and marking lessons done.

use std::collections::HashMap;

use laravel::db;
use serde_json::json;

use super::certify;
use super::manage_courses::{note, outline};
use crate::domains::lms::application::ports::{Journal, Ports};
use crate::domains::lms::domain::repositories::{
    CertificateRepository, CourseRepository, EnrollmentRepository, QuizRepository,
};
use crate::domains::lms::domain::{
    AuditAction, COURSE_COMPLETED, CourseVersion, Enrollment, LessonFile, Outline, Progress, QuizStanding,
    StudyRefusal, policies,
};
use crate::domains::organization::manage_delegations;
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, StudyRefusal>>;

/// Who is asking: their employee record when they work here today, and whether they keep learning.
#[derive(Clone, Copy, Debug)]
pub struct Learner {
    pub employee_id: Option<u64>,
    pub manages: bool,
}

/// One course on a person's list.
pub struct Learning {
    pub enrollment: Enrollment,
    pub version: CourseVersion,
    pub mandatory: bool,
    pub done: u32,
    pub total: u32,
    pub seconds: u32,
    /// Whether any lesson was opened.
    pub started: bool,
    /// Where they are with the quiz, when the version has one.
    pub quiz: Option<QuizStanding>,
    pub certificate_id: Option<u64>,
}

/// An enrolment opened: everything in its version, and how far the person is.
pub struct Studying {
    pub enrollment: Enrollment,
    pub outline: Outline,
    pub progress: Vec<Progress>,
    pub mandatory: bool,
    pub quiz: Option<QuizStanding>,
}

/// What marking a lesson done led to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finished {
    Lesson,
    /// Every lesson is done; the quiz is what remains.
    QuizNext,
    Course,
}

/// The account's employee record, when that person works here today.
pub async fn employee_of(ports: &impl Ports, scope: TenantScope, user_id: u64) -> laravel::Result<Option<u64>> {
    Ok(manage_delegations::person_of(ports.organization(), scope, user_id)
        .await?
        .filter(|person| person.here())
        .map(|person| person.id))
}

pub async fn my_learning(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Learning>> {
    let enrollments: Vec<Enrollment> = ports
        .enrollments()
        .of_employee(scope, employee_id)
        .await?
        .into_iter()
        .filter(|one| one.cancelled_on.is_none())
        .collect();
    let ids: Vec<u64> = enrollments.iter().map(|one| one.id).collect();
    let version_ids: Vec<u64> = enrollments.iter().map(|one| one.version_id).collect();
    let totals: HashMap<u64, u32> = ports
        .courses()
        .lesson_counts(scope, &version_ids)
        .await?
        .into_iter()
        .collect();
    let mut progress: HashMap<u64, Vec<Progress>> = HashMap::new();
    for one in ports.enrollments().progress(scope, &ids).await? {
        progress.entry(one.enrollment_id).or_default().push(one);
    }
    let mut certificates: HashMap<u64, u64> = ports
        .certificates()
        .of_enrollments(scope, &ids)
        .await?
        .into_iter()
        .map(|one| (one.enrollment_id, one.id))
        .collect();
    let mut list = Vec::with_capacity(enrollments.len());
    for enrollment in enrollments {
        let (Some(course), Some(version)) = (
            ports.courses().find(scope, enrollment.course_id).await?,
            ports.courses().version(scope, enrollment.version_id).await?,
        ) else {
            continue;
        };
        let own = progress.remove(&enrollment.id).unwrap_or_default();
        list.push(Learning {
            quiz: quiz_of(ports, scope, &enrollment).await?,
            certificate_id: certificates.remove(&enrollment.id),
            mandatory: course.settings.mandatory,
            done: u32::try_from(own.iter().filter(|one| one.completed_on.is_some()).count()).unwrap_or(u32::MAX),
            total: totals.get(&enrollment.version_id).copied().unwrap_or(0),
            seconds: own.iter().map(|one| one.seconds).sum(),
            started: !own.is_empty(),
            version,
            enrollment,
        });
    }
    // What still has to be done first, the nearest due date before the rest.
    list.sort_by_key(|one| {
        (
            one.enrollment.completed_on.is_some(),
            one.enrollment.due_on.is_none(),
            one.enrollment.due_on,
            one.enrollment.id,
        )
    });

    Ok(list)
}

/// Where the person is with their version's quiz, when it has one.
pub(super) async fn quiz_of(
    ports: &impl Ports,
    scope: TenantScope,
    enrollment: &Enrollment,
) -> laravel::Result<Option<QuizStanding>> {
    let Some(quiz) = ports.quizzes().quiz(scope, enrollment.version_id).await? else {
        return Ok(None);
    };
    let attempts = ports.quizzes().attempts(scope, &[enrollment.id]).await?;

    Ok(Some(policies::quiz_standing(
        quiz.settings,
        &attempts,
        enrollment.extra_attempts,
    )))
}

/// The enrolment, when it is the learner's own and was not taken back.
pub(super) async fn own(
    ports: &impl Ports,
    scope: TenantScope,
    learner: &Learner,
    enrollment_id: u64,
) -> laravel::Result<Option<Enrollment>> {
    let Some(employee) = learner.employee_id else {
        return Ok(None);
    };

    Ok(ports
        .enrollments()
        .enrollment(scope, enrollment_id)
        .await?
        .filter(|one| one.employee_id == employee && one.cancelled_on.is_none()))
}

/// The learner's enrolment, when the lesson is one of its version's.
async fn own_lesson(
    ports: &impl Ports,
    scope: TenantScope,
    learner: &Learner,
    enrollment_id: u64,
    lesson_id: u64,
) -> laravel::Result<Option<Enrollment>> {
    let Some(enrollment) = own(ports, scope, learner, enrollment_id).await? else {
        return Ok(None);
    };
    let lesson = ports.courses().lesson(scope, lesson_id).await?;

    Ok(lesson
        .is_some_and(|lesson| lesson.version_id == enrollment.version_id)
        .then_some(enrollment))
}

pub async fn open(ports: &impl Ports, scope: TenantScope, learner: &Learner, enrollment_id: u64) -> Done<Studying> {
    let Some(enrollment) = own(ports, scope, learner, enrollment_id).await? else {
        return Ok(Err(StudyRefusal::Unknown));
    };
    let (Some(course), Some(version)) = (
        ports.courses().find(scope, enrollment.course_id).await?,
        ports.courses().version(scope, enrollment.version_id).await?,
    ) else {
        return Ok(Err(StudyRefusal::Unknown));
    };

    Ok(Ok(Studying {
        outline: outline(ports, scope, version).await?,
        progress: ports.enrollments().progress(scope, &[enrollment.id]).await?,
        mandatory: course.settings.mandatory,
        quiz: quiz_of(ports, scope, &enrollment).await?,
        enrollment,
    }))
}

/// The page says the person is studying this lesson. The time counted is what passed on the
/// server's clock since their last beat, bounded. Returns the lesson's total, in seconds.
pub async fn beat(
    ports: &impl Ports,
    tenant: &Tenant,
    learner: &Learner,
    enrollment_id: u64,
    lesson_id: u64,
) -> Done<u32> {
    let scope = TenantScope::of(tenant);
    let Some(enrollment) = own_lesson(ports, scope, learner, enrollment_id, lesson_id).await? else {
        return Ok(Err(StudyRefusal::Unknown));
    };
    let employee = enrollment.employee_id;

    db::transaction(async |_| {
        ports.enrollments().lock_study(scope, employee).await?;
        let now = laravel::now().timestamp();
        let seconds = policies::credit(ports.enrollments().last_beat(scope, employee).await?, now);
        let total = ports
            .enrollments()
            .beat(
                scope,
                employee,
                enrollment_id,
                lesson_id,
                seconds,
                now,
                tenancy::today(),
            )
            .await?;

        Ok::<_, laravel::Error>(Ok(total))
    })
    .await
}

/// Whether every lesson of the enrolment's version is marked done.
pub(super) async fn lessons_done(
    ports: &impl Ports,
    scope: TenantScope,
    enrollment: &Enrollment,
) -> laravel::Result<bool> {
    let Some(version) = ports.courses().version(scope, enrollment.version_id).await? else {
        return Ok(false);
    };
    let whole = outline(ports, scope, version).await?;
    let progress = ports.enrollments().progress(scope, &[enrollment.id]).await?;

    Ok(policies::all_done(&whole, &progress))
}

/// Completes the enrolment, once, when everything its version asks for is done: every lesson, and
/// the quiz passed when there is one. A certificate is given with it. Call it in the transaction
/// that holds the learner's study lock.
pub(super) async fn complete_if_done(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    enrollment_id: u64,
) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    // Read under the lock: two lessons finished at once must see each other.
    let Some(current) = ports.enrollments().enrollment(scope, enrollment_id).await? else {
        return Ok(false);
    };
    if current.completed_on.is_some() || current.cancelled_on.is_some() {
        return Ok(false);
    }
    if !lessons_done(ports, scope, &current).await? {
        return Ok(false);
    }
    if quiz_of(ports, scope, &current).await?.is_some_and(|quiz| !quiz.passed) {
        return Ok(false);
    }
    let today = tenancy::today();
    if !ports.enrollments().complete(scope, enrollment_id, today).await? {
        return Ok(false);
    }
    let meta = json!({
        "enrollment_id": enrollment_id,
        "version_id": current.version_id,
        "employee_id": current.employee_id,
    });
    note(
        ports,
        tenant,
        Some(user),
        AuditAction::CourseCompleted,
        current.course_id,
        meta.clone(),
    )
    .await?;
    let mut payload = meta;
    payload["course_id"] = json!(current.course_id);
    let subject = format!("lms_enrollment:{enrollment_id}");
    ports
        .journal()
        .publish(tenant, Some(user), COURSE_COMPLETED, &subject, payload)
        .await?;
    certify::issue(ports, tenant, user, &current).await?;

    Ok(true)
}

/// Marks a lesson done. With the last one the course is completed, once, unless a quiz remains.
pub async fn finish(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    learner: &Learner,
    enrollment_id: u64,
    lesson_id: u64,
) -> Done<Finished> {
    let scope = TenantScope::of(tenant);
    let Some(enrollment) = own_lesson(ports, scope, learner, enrollment_id, lesson_id).await? else {
        return Ok(Err(StudyRefusal::Unknown));
    };

    db::transaction(async |_| {
        ports.enrollments().lock_study(scope, enrollment.employee_id).await?;
        if !ports
            .enrollments()
            .finish_lesson(scope, enrollment_id, lesson_id, tenancy::today())
            .await?
        {
            return Ok(Err(StudyRefusal::NotOpened));
        }
        if Box::pin(complete_if_done(ports, tenant, user, enrollment_id)).await? {
            return Ok(Ok(Finished::Course));
        }
        let quiz_waits = quiz_of(ports, scope, &enrollment)
            .await?
            .is_some_and(|quiz| !quiz.passed)
            && lessons_done(ports, scope, &enrollment).await?;

        Ok::<_, laravel::Error>(Ok(if quiz_waits {
            Finished::QuizNext
        } else {
            Finished::Lesson
        }))
    })
    .await
}

/// The file of a lesson, for whoever keeps learning or is enrolled on the version it belongs to.
/// To anyone else it does not exist.
pub async fn lesson_file(
    ports: &impl Ports,
    scope: TenantScope,
    learner: &Learner,
    lesson_id: u64,
) -> Done<LessonFile> {
    let Some(lesson) = ports.courses().lesson(scope, lesson_id).await? else {
        return Ok(Err(StudyRefusal::Unknown));
    };
    let enrolled = match learner.employee_id {
        _ if learner.manages => true,
        Some(employee) => ports
            .enrollments()
            .of_employee(scope, employee)
            .await?
            .iter()
            .any(|one| one.version_id == lesson.version_id && one.cancelled_on.is_none()),
        None => false,
    };

    Ok(lesson.content.file.filter(|_| enrolled).ok_or(StudyRefusal::Unknown))
}
