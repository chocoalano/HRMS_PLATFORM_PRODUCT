//! Taking a quiz. The server draws the questions, keeps the time and counts the attempts; which
//! answer is right never leaves it.

use laravel::db;
use laravel::str;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::json;

use super::assign_courses::people;
use super::study::{Learner, complete_if_done, lessons_done, own, quiz_of};
use crate::domains::lms::application::ports::{Journal, Ports, Team};
use crate::domains::lms::domain::repositories::{CourseRepository, EnrollmentRepository, QuizRepository};
use crate::domains::lms::domain::{
    AssignRefusal, Attempt, AttemptStatus, AuditAction, AuditEntry, Closing, Enrollment, NewAttempt, Presented,
    QuestionKind, QuizItem, QuizSettings, QuizStanding, TakeRefusal, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, TakeRefusal>>;

/// A question as it is asked: its words and the answers in the order drawn for this attempt, and
/// nothing about which is right.
pub struct Shown {
    pub item: u64,
    pub kind: QuestionKind,
    pub text: String,
    pub options: Vec<String>,
}

/// The attempt waiting to be sent.
pub struct Running {
    pub id: u64,
    pub number: u32,
    /// By the server's clock; `None` without a time limit.
    pub remaining_seconds: Option<i64>,
    pub questions: Vec<Shown>,
}

/// An attempt that ended.
pub struct Past {
    pub number: u32,
    pub expired: bool,
    pub percent: u32,
    pub passed: bool,
    pub on: Date,
}

/// The quiz page of one enrolment.
pub struct Sitting {
    pub enrollment: Enrollment,
    pub title: String,
    pub settings: QuizSettings,
    /// Questions in one attempt.
    pub asked: u32,
    pub standing: QuizStanding,
    /// The quiz opens once every lesson is marked done.
    pub lessons_done: bool,
    pub running: Option<Running>,
    /// The newest first.
    pub past: Vec<Past>,
}

/// Puts in a random order.
fn shuffled<T>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut keyed: Vec<(String, T)> = items.into_iter().map(|one| (str::uuid().to_string(), one)).collect();
    keyed.sort_by(|left, right| left.0.cmp(&right.0));

    keyed.into_iter().map(|(_, one)| one).collect()
}

/// The questions one attempt asks: drawn and ordered at random, and so are their answers. "True"
/// stays before "false".
fn draw(items: Vec<QuizItem>, settings: QuizSettings) -> Vec<Presented> {
    let wanted = settings
        .draw
        .and_then(|draw| usize::try_from(draw).ok())
        .unwrap_or(usize::MAX);

    shuffled(items)
        .into_iter()
        .take(wanted)
        .map(|item| {
            let places = 0..u8::try_from(item.content.options.len()).unwrap_or(u8::MAX);
            let order = match item.content.kind {
                QuestionKind::Boolean => places.collect(),
                QuestionKind::Choice => shuffled(places),
            };

            Presented { item: item.id, order }
        })
        .collect()
}

fn shown(items: &[QuizItem], presented: &[Presented]) -> Vec<Shown> {
    presented
        .iter()
        .filter_map(|one| {
            let item = items.iter().find(|item| item.id == one.item)?;

            Some(Shown {
                item: item.id,
                kind: item.content.kind,
                text: item.content.text.clone(),
                options: one
                    .order
                    .iter()
                    .filter_map(|at| item.content.options.get(usize::from(*at)).cloned())
                    .collect(),
            })
        })
        .collect()
}

async fn note(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    enrollment_id: u64,
    mut meta: serde_json::Value,
) -> laravel::Result<()> {
    meta["enrollment_id"] = json!(enrollment_id);
    let entry = AuditEntry {
        action,
        subject: format!("lms_enrollment:{enrollment_id}"),
        meta,
    };

    ports.journal().audit(tenant, actor, entry).await
}

/// Tells whoever keeps learning, once, that someone has no attempt left.
async fn tell_exhausted(ports: &impl Ports, tenant: &Tenant, enrollment: &Enrollment) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let Some(standing) = quiz_of(ports, scope, enrollment).await?.filter(QuizStanding::exhausted) else {
        return Ok(());
    };
    let (Some(version), Some(person)) = (
        ports.courses().version(scope, enrollment.version_id).await?,
        people(ports, scope).await?.remove(&enrollment.employee_id),
    ) else {
        return Ok(());
    };
    let key = format!("lms:exhausted:{}:{}", enrollment.id, standing.used);
    let title = format!(
        "{} belum lulus dan kehabisan percobaan kuis \"{}\".",
        person.name, version.title
    );
    let link = format!("/lms/courses/{}", enrollment.course_id);
    let except: Vec<u64> = person.user_id.into_iter().collect();

    ports
        .team()
        .notify_keepers(tenant, &except, &key, &title, Some(&link))
        .await
}

/// Ends an attempt whose time ran out: it counts, and scores nothing.
async fn expire(
    ports: &impl Ports,
    tenant: &Tenant,
    enrollment: &Enrollment,
    attempt: &Attempt,
    now: Timestamp,
) -> laravel::Result<bool> {
    let closing = Closing {
        status: AttemptStatus::Expired,
        at: now,
        answers: Vec::new(),
        correct: 0,
        passed: false,
    };
    if !ports
        .quizzes()
        .close_attempt(TenantScope::of(tenant), attempt.id, &closing)
        .await?
    {
        return Ok(false);
    }
    let meta = json!({ "attempt_id": attempt.id, "number": attempt.number });
    note(ports, tenant, None, AuditAction::QuizExpired, enrollment.id, meta).await?;
    tell_exhausted(ports, tenant, enrollment).await?;

    Ok(true)
}

/// Ends the enrolment's attempts that ran out of time. Call it under the learner's study lock.
async fn settle_overdue(ports: &impl Ports, tenant: &Tenant, enrollment: &Enrollment) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    for attempt in ports
        .quizzes()
        .attempts(TenantScope::of(tenant), &[enrollment.id])
        .await?
    {
        if attempt.status == AttemptStatus::Open && policies::late(attempt.deadline_at, now) {
            expire(ports, tenant, enrollment, &attempt, now).await?;
        }
    }

    Ok(())
}

/// Ends every attempt of the tenant that ran out of time, for the daily job. Returns how many.
pub async fn expire_all(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<u32> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let mut expired = 0;
    for attempt in ports.quizzes().open_attempts(scope).await? {
        if !policies::late(attempt.deadline_at, now) {
            continue;
        }
        let Some(enrollment) = ports.enrollments().enrollment(scope, attempt.enrollment_id).await? else {
            continue;
        };
        let ended = db::transaction(async |_| {
            ports.enrollments().lock_study(scope, enrollment.employee_id).await?;

            Box::pin(expire(ports, tenant, &enrollment, &attempt, now)).await
        })
        .await?;
        expired += u32::from(ended);
    }

    Ok(expired)
}

/// The quiz page: how many attempts there are, what came of them, and the one that is running.
pub async fn sitting(ports: &impl Ports, tenant: &Tenant, learner: &Learner, enrollment_id: u64) -> Done<Sitting> {
    let scope = TenantScope::of(tenant);
    let Some(enrollment) = own(ports, scope, learner, enrollment_id).await? else {
        return Ok(Err(TakeRefusal::Unknown));
    };
    let (Some(quiz), Some(version)) = (
        ports.quizzes().quiz(scope, enrollment.version_id).await?,
        ports.courses().version(scope, enrollment.version_id).await?,
    ) else {
        return Ok(Err(TakeRefusal::Unknown));
    };
    db::transaction(async |_| {
        ports.enrollments().lock_study(scope, enrollment.employee_id).await?;

        Box::pin(settle_overdue(ports, tenant, &enrollment)).await
    })
    .await?;
    let attempts = ports.quizzes().attempts(scope, &[enrollment.id]).await?;
    let running = match attempts.iter().find(|one| one.status == AttemptStatus::Open) {
        Some(attempt) => {
            let items = ports.quizzes().items(scope, version.id).await?;
            let now = laravel::now().timestamp();

            Some(Running {
                id: attempt.id,
                number: attempt.number,
                remaining_seconds: attempt
                    .deadline_at
                    .map(|deadline| (deadline.as_second() - now.as_second()).max(0)),
                questions: shown(&items, &attempt.presented),
            })
        }
        None => None,
    };
    let past = attempts
        .iter()
        .rev()
        .filter(|one| one.status != AttemptStatus::Open)
        .map(|one| Past {
            number: one.number,
            expired: one.status == AttemptStatus::Expired,
            percent: policies::percent(one.correct, one.total),
            passed: one.passed,
            on: tenancy::date_of(one.started_at),
        })
        .collect();

    Ok(Ok(Sitting {
        title: version.title,
        settings: quiz.settings,
        asked: quiz.asked(),
        standing: policies::quiz_standing(quiz.settings, &attempts, enrollment.extra_attempts),
        lessons_done: lessons_done(ports, scope, &enrollment).await?,
        running,
        past,
        enrollment,
    }))
}

/// Starts an attempt, or gives back the one already running: asked twice, there is one.
pub async fn start(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    learner: &Learner,
    enrollment_id: u64,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let Some(enrollment) = own(ports, scope, learner, enrollment_id).await? else {
        return Ok(Err(TakeRefusal::Unknown));
    };
    let Some(quiz) = ports.quizzes().quiz(scope, enrollment.version_id).await? else {
        return Ok(Err(TakeRefusal::Unknown));
    };

    db::transaction(async |_| {
        ports.enrollments().lock_study(scope, enrollment.employee_id).await?;
        Box::pin(settle_overdue(ports, tenant, &enrollment)).await?;
        let attempts = ports.quizzes().attempts(scope, &[enrollment_id]).await?;
        if let Some(running) = attempts.iter().find(|one| one.status == AttemptStatus::Open) {
            return Ok(Ok(running.id));
        }
        // Read under the lock: it may have been completed or taken back meanwhile.
        let Some(current) = ports
            .enrollments()
            .enrollment(scope, enrollment_id)
            .await?
            .filter(|one| one.cancelled_on.is_none())
        else {
            return Ok(Err(TakeRefusal::Unknown));
        };
        let standing = policies::quiz_standing(quiz.settings, &attempts, current.extra_attempts);
        if standing.passed || current.completed_on.is_some() {
            return Ok(Err(TakeRefusal::Passed));
        }
        if !lessons_done(ports, scope, &current).await? {
            return Ok(Err(TakeRefusal::LessonsFirst));
        }
        if standing.used >= standing.allowed {
            return Ok(Err(TakeRefusal::NoAttemptsLeft));
        }
        let items = ports.quizzes().items(scope, current.version_id).await?;
        let presented = draw(items, quiz.settings);
        if presented.is_empty() {
            return Ok(Err(TakeRefusal::Unknown));
        }
        let now = laravel::now().timestamp();
        let number = standing.used + 1;
        let id = ports
            .quizzes()
            .add_attempt(
                scope,
                NewAttempt {
                    enrollment_id,
                    employee_id: current.employee_id,
                    version_id: current.version_id,
                    number,
                    started_at: now,
                    deadline_at: quiz.settings.time_limit_minutes.map(|minutes| {
                        now.checked_add(laravel::time::SignedDuration::from_mins(i64::from(minutes)))
                            .unwrap_or(now)
                    }),
                    presented,
                },
            )
            .await?;
        let meta = json!({ "attempt_id": id, "number": number });
        note(ports, tenant, Some(user), AuditAction::QuizStarted, enrollment_id, meta).await?;

        Ok::<_, laravel::Error>(Ok(id))
    })
    .await
}

/// What became of an attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub percent: u32,
    pub passed: bool,
}

/// Grades the answers. Sent twice, the first stands; sent after the time ran out, they are not
/// taken and the attempt is spent.
pub async fn submit(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    learner: &Learner,
    enrollment_id: u64,
    attempt_id: u64,
    chosen: &[(u64, u8)],
) -> Done<Outcome> {
    let scope = TenantScope::of(tenant);
    let Some(enrollment) = own(ports, scope, learner, enrollment_id).await? else {
        return Ok(Err(TakeRefusal::Unknown));
    };
    let Some(quiz) = ports.quizzes().quiz(scope, enrollment.version_id).await? else {
        return Ok(Err(TakeRefusal::Unknown));
    };

    db::transaction(async |_| {
        ports.enrollments().lock_study(scope, enrollment.employee_id).await?;
        let Some(attempt) = ports
            .quizzes()
            .attempt(scope, attempt_id)
            .await?
            .filter(|one| one.enrollment_id == enrollment_id)
        else {
            return Ok(Err(TakeRefusal::Unknown));
        };
        match attempt.status {
            AttemptStatus::Submitted => {
                return Ok(Ok(Outcome {
                    percent: policies::percent(attempt.correct, attempt.total),
                    passed: attempt.passed,
                }));
            }
            AttemptStatus::Expired => return Ok(Err(TakeRefusal::TimeUp)),
            AttemptStatus::Open => {}
        }
        let now = laravel::now().timestamp();
        if policies::late(attempt.deadline_at, now) {
            Box::pin(expire(ports, tenant, &enrollment, &attempt, now)).await?;
            return Ok(Err(TakeRefusal::TimeUp));
        }
        let items = ports.quizzes().items(scope, attempt.version_id).await?;
        let (answers, correct) = policies::grade(&items, &attempt.presented, chosen);
        let passed = policies::passes(correct, attempt.total, quiz.settings.pass_score);
        let closing = Closing {
            status: AttemptStatus::Submitted,
            at: now,
            answers,
            correct,
            passed,
        };
        ports.quizzes().close_attempt(scope, attempt.id, &closing).await?;
        let percent = policies::percent(correct, attempt.total);
        let meta = json!({
            "attempt_id": attempt.id,
            "number": attempt.number,
            "percent": percent,
            "passed": passed,
        });
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::QuizSubmitted,
            enrollment_id,
            meta,
        )
        .await?;
        if passed {
            Box::pin(complete_if_done(ports, tenant, user, enrollment_id)).await?;
        } else {
            tell_exhausted(ports, tenant, &enrollment).await?;
        }

        Ok::<_, laravel::Error>(Ok(Outcome { percent, passed }))
    })
    .await
}

/// L&D gives one more attempt to someone who has none left. `seen` is how many were allowed on the
/// screen it was pressed on, so that two presses give one.
pub async fn grant_attempt(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    enrollment_id: u64,
    seen: u32,
) -> laravel::Result<Result<(), AssignRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.enrollments().enrollment(scope, enrollment_id).await? else {
        return Ok(Err(AssignRefusal::Unknown));
    };

    db::transaction(async |_| {
        ports.enrollments().lock_study(scope, found.employee_id).await?;
        let Some(enrollment) = ports
            .enrollments()
            .enrollment(scope, enrollment_id)
            .await?
            .filter(|one| one.cancelled_on.is_none())
        else {
            return Ok(Err(AssignRefusal::Unknown));
        };
        Box::pin(settle_overdue(ports, tenant, &enrollment)).await?;
        let Some(standing) = quiz_of(ports, scope, &enrollment).await? else {
            return Ok(Err(AssignRefusal::Unknown));
        };
        if standing.allowed != seen {
            return Ok(Ok(()));
        }
        if enrollment.completed_on.is_some() || !standing.exhausted() {
            return Ok(Err(AssignRefusal::AttemptsLeft));
        }
        ports.enrollments().grant_attempt(scope, enrollment_id).await?;
        let meta = json!({ "employee_id": enrollment.employee_id, "allowed": standing.allowed + 1 });
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::AttemptGranted,
            enrollment_id,
            meta,
        )
        .await?;
        if let (Some(person), Some(version)) = (
            people(ports, scope).await?.remove(&enrollment.employee_id),
            ports.courses().version(scope, enrollment.version_id).await?,
        ) && let Some(account) = person.user_id
        {
            let key = format!("lms:attempt:{enrollment_id}:{}", standing.allowed + 1);
            let title = format!("Anda mendapat satu percobaan lagi untuk kuis \"{}\".", version.title);
            let link = format!("/lms/learning/{enrollment_id}/quiz");
            ports.team().notify(tenant, account, &key, &title, Some(&link)).await?;
        }

        Ok(Ok(()))
    })
    .await
}
