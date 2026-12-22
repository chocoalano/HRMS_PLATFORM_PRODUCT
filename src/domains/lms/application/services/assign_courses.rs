//! Who is to learn what: rules that take people in by department, branch, position or as new
//! hires, people L&D names, and taking an assignment back. People who have left, or have not yet
//! started, are never assigned; a new hire is taken in once they are active.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_courses::note;
use super::study::complete_if_done;
use crate::domains::lms::application::commands::Assigning;
use crate::domains::lms::application::ports::{Journal, Ports, Team};
use crate::domains::lms::domain::repositories::{
    CertificateRepository, CourseRepository, EnrollmentRepository, QuizRepository,
};
use crate::domains::lms::domain::{
    AssignRefusal, AssignmentRule, Attempt, AttemptStatus, AuditAction, COURSE_ASSIGNED, Certificate, Closing, Course,
    CourseVersion, Enrollment, NewEnrollment, Progress, Quiz, QuizStanding, RuleTarget, Source, policies,
};
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, AssignRefusal>>;

/// One enrolment as L&D follows it.
pub struct Enrollee {
    pub enrollment: Enrollment,
    /// `None` once their record is gone.
    pub person: Option<Person>,
    pub version_number: u32,
    /// Lessons marked done, and all the lessons of their version.
    pub done: u32,
    pub total: u32,
    pub seconds: u32,
    /// Whether any lesson was opened.
    pub started: bool,
    /// Where they are with their version's quiz, when it has one.
    pub quiz: Option<QuizStanding>,
    pub certificate: Option<Certificate>,
}

/// The latest round of each person on each course, leaving out what was taken back.
pub fn latest(enrollments: Vec<Enrollment>) -> Vec<Enrollment> {
    let mut latest: HashMap<(u64, u64), Enrollment> = HashMap::new();
    for one in enrollments.into_iter().filter(|one| one.cancelled_on.is_none()) {
        let key = (one.course_id, one.employee_id);
        if latest.get(&key).is_none_or(|held| held.round < one.round) {
            latest.insert(key, one);
        }
    }
    let mut latest: Vec<Enrollment> = latest.into_values().collect();
    latest.sort_by_key(|one| one.id);

    latest
}

/// Everyone with a record, by employee id.
pub async fn people(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Person>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person))
        .collect())
}

pub async fn rules(ports: &impl Ports, scope: TenantScope, course_id: u64) -> laravel::Result<Vec<AssignmentRule>> {
    ports.enrollments().rules(scope, course_id).await
}

/// The course and the version new enrolments get, when it can be assigned.
async fn assignable(
    ports: &impl Ports,
    scope: TenantScope,
    course_id: u64,
) -> laravel::Result<Result<(Course, CourseVersion), AssignRefusal>> {
    let Some(course) = ports.courses().find(scope, course_id).await? else {
        return Ok(Err(AssignRefusal::Unknown));
    };
    if course.archived {
        return Ok(Err(AssignRefusal::Archived));
    }
    let Some(version) = course.published_version_id else {
        return Ok(Err(AssignRefusal::NotPublished));
    };
    let Some(version) = ports.courses().version(scope, version).await? else {
        return Ok(Err(AssignRefusal::Unknown));
    };

    Ok(Ok((course, version)))
}

/// Tells a person of an assignment made today, once: assigned again after it was taken back, on
/// another day or with another due date, they are told again.
pub(super) async fn tell(
    ports: &impl Ports,
    tenant: &Tenant,
    person: &Person,
    title: &str,
    enrollment: (u64, u64, u32),
    due_on: Option<Date>,
) -> laravel::Result<()> {
    let Some(account) = person.user_id else {
        return Ok(());
    };
    let (course, id, round) = enrollment;
    let due = due_on.map(|day| day.to_string()).unwrap_or_default();
    let key = format!("lms:assigned:{course}:{}:{round}:{}:{due}", person.id, tenancy::today());
    let by = due_on.map_or_else(String::new, |day| {
        format!(" Selesaikan paling lambat {}.", policies::spoken_day(day))
    });
    let title = format!("Kursus \"{title}\" ditugaskan kepada Anda.{by}");
    let link = format!("/lms/learning/{id}");

    ports.team().notify(tenant, account, &key, &title, Some(&link)).await
}

/// What the rest of the platform hears of a batch of assignments, and the trail.
pub(super) async fn assigned(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    version: &CourseVersion,
    employee_ids: &[u64],
) -> laravel::Result<()> {
    let meta = json!({ "version_id": version.id, "employee_ids": employee_ids });
    note(
        ports,
        tenant,
        actor,
        AuditAction::Assigned,
        version.course_id,
        meta.clone(),
    )
    .await?;
    let mut payload = meta;
    payload["course_id"] = json!(version.course_id);
    let subject = format!("lms_course:{}", version.course_id);

    ports
        .journal()
        .publish(tenant, actor, COURSE_ASSIGNED, &subject, payload)
        .await
}

/// Enrols whoever the course's rules take in and is not enrolled yet, and says how many. Running
/// it again enrols nobody twice: someone with any enrolment of the course, also one taken back or
/// finished, is left as they are.
pub async fn apply(ports: &impl Ports, tenant: &Tenant, course_id: u64) -> laravel::Result<u32> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Ok((course, version)) = assignable(ports, scope, course_id).await? else {
            return Ok(0);
        };
        let rules = ports.enrollments().rules(scope, course_id).await?;
        if rules.is_empty() {
            return Ok(0);
        }
        let known: HashSet<u64> = ports
            .enrollments()
            .of_course(scope, course_id)
            .await?
            .into_iter()
            .map(|one| one.employee_id)
            .collect();
        let today = tenancy::today();
        let due_on = policies::due_on(today, course.settings.due_days);
        let mut people: Vec<Person> = people(ports, scope).await?.into_values().collect();
        people.sort_by_key(|person| person.id);
        let mut enrolled = Vec::new();
        for person in people.iter().filter(|person| !known.contains(&person.id)) {
            let Some(rule) = rules.iter().find(|rule| policies::matches(&rule.target, person)) else {
                continue;
            };
            let id = ports
                .enrollments()
                .enroll(
                    scope,
                    NewEnrollment {
                        course_id,
                        version_id: version.id,
                        employee_id: person.id,
                        round: 1,
                        source: rule.target.kind(),
                        assigned_on: today,
                        due_on,
                        assigned_by_sub: None,
                    },
                )
                .await?;
            tell(ports, tenant, person, &version.title, (course_id, id, 1), due_on).await?;
            enrolled.push(person.id);
        }
        if !enrolled.is_empty() {
            assigned(ports, tenant, None, &version, &enrolled).await?;
        }

        Ok::<_, laravel::Error>(u32::try_from(enrolled.len()).unwrap_or(u32::MAX))
    })
    .await
}

/// Applies the rules of every course that has any.
pub async fn apply_all(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<u32> {
    let scope = TenantScope::of(tenant);
    let mut courses: Vec<u64> = ports
        .enrollments()
        .all_rules(scope)
        .await?
        .into_iter()
        .map(|rule| rule.course_id)
        .collect();
    courses.sort_unstable();
    courses.dedup();
    let mut enrolled = 0;
    for course in courses {
        enrolled += apply(ports, tenant, course).await?;
    }

    Ok(enrolled)
}

/// The target as it is kept, when it names something.
fn tidy(target: RuleTarget) -> Option<RuleTarget> {
    let name = |name: String| policies::title(&name);

    Some(match target {
        RuleTarget::Department(one) => RuleTarget::Department(name(one)?),
        RuleTarget::Branch(one) => RuleTarget::Branch(name(one)?),
        RuleTarget::Position(one) => RuleTarget::Position(name(one)?),
        new_hire @ RuleTarget::NewHire { .. } => new_hire,
    })
}

/// Adds a rule and applies the course's rules at once. Returns how many that enrolled; a course
/// that is not published yet enrols when it is.
pub async fn add_rule(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    course_id: u64,
    target: RuleTarget,
) -> Done<u32> {
    let scope = TenantScope::of(tenant);
    let Some(target) = tidy(target) else {
        return Ok(Err(AssignRefusal::BadRule));
    };
    let added = db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Some(course) = ports.courses().find(scope, course_id).await? else {
            return Ok(Err(AssignRefusal::Unknown));
        };
        if course.archived {
            return Ok(Err(AssignRefusal::Archived));
        }
        let rules = ports.enrollments().rules(scope, course_id).await?;
        if rules
            .iter()
            .any(|rule| rule.target.kind() == target.kind() && rule.target.value().eq_ignore_ascii_case(target.value()))
        {
            return Ok(Err(AssignRefusal::DuplicateRule));
        }
        let id = ports
            .enrollments()
            .add_rule(scope, course_id, &target, &user.sub)
            .await?;
        let meta = json!({ "rule_id": id, "kind": target.kind().as_str() });
        note(ports, tenant, Some(user), AuditAction::RuleAdded, course_id, meta).await?;

        Ok::<_, laravel::Error>(Ok(()))
    })
    .await?;
    match added {
        Ok(()) => apply(ports, tenant, course_id).await.map(Ok),
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// Stops a rule taking anyone else in. Who it enrolled stays enrolled.
pub async fn remove_rule(ports: &impl Ports, tenant: &Tenant, user: &User, rule_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some(rule) = ports.enrollments().rule(scope, rule_id).await? else {
            return Ok(Err(AssignRefusal::Unknown));
        };
        ports.courses().lock(scope, rule.course_id).await?;
        ports.enrollments().remove_rule(scope, rule_id).await?;
        let meta = json!({ "rule_id": rule_id, "kind": rule.target.kind().as_str() });
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::RuleRemoved,
            rule.course_id,
            meta,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Enrols the people named, or puts back what was taken from them. Returns how many; those
/// enrolled already are left as they are.
pub async fn assign(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64, asked: Assigning) -> Done<u32> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    if asked.due_on.is_some_and(|day| day < today) {
        return Ok(Err(AssignRefusal::BadDueDate));
    }

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let (course, version) = match assignable(ports, scope, course_id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let everyone = people(ports, scope).await?;
        let mut ids = asked.employee_ids.clone();
        ids.sort_unstable();
        ids.dedup();
        let mut chosen = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(person) = everyone.get(&id).filter(|person| person.here()) else {
                return Ok(Err(AssignRefusal::NotEligible));
            };
            chosen.push(person);
        }
        // A later round replaces the earlier ones.
        let mut latest: HashMap<u64, Enrollment> = HashMap::new();
        for one in ports.enrollments().of_course(scope, course_id).await? {
            if latest.get(&one.employee_id).is_none_or(|held| held.round < one.round) {
                latest.insert(one.employee_id, one);
            }
        }
        let due_on = asked
            .due_on
            .or_else(|| policies::due_on(today, course.settings.due_days));
        let mut enrolled = Vec::new();
        for person in chosen {
            match latest.get(&person.id) {
                Some(held) if held.cancelled_on.is_none() => continue,
                Some(held) => {
                    ports
                        .enrollments()
                        .reinstate(scope, held.id, today, due_on, &user.sub)
                        .await?;
                    // Everything may have been done as it was taken back; nothing else would
                    // complete it then.
                    ports.enrollments().lock_study(scope, person.id).await?;
                    if !Box::pin(complete_if_done(ports, tenant, user, held.id)).await? {
                        let which = (course_id, held.id, held.round);
                        tell(ports, tenant, person, &version.title, which, due_on).await?;
                    }
                }
                None => {
                    let id = ports
                        .enrollments()
                        .enroll(
                            scope,
                            NewEnrollment {
                                course_id,
                                version_id: version.id,
                                employee_id: person.id,
                                round: 1,
                                source: Source::Manual,
                                assigned_on: today,
                                due_on,
                                assigned_by_sub: Some(user.sub.clone()),
                            },
                        )
                        .await?;
                    tell(ports, tenant, person, &version.title, (course_id, id, 1), due_on).await?;
                }
            }
            enrolled.push(person.id);
        }
        if enrolled.is_empty() {
            return Ok(Err(AssignRefusal::AlreadyEnrolled));
        }
        assigned(ports, tenant, Some(user), &version, &enrolled).await?;

        Ok(Ok(u32::try_from(enrolled.len()).unwrap_or(u32::MAX)))
    })
    .await
}

/// Takes an unfinished enrolment back. Its row and progress stay.
pub async fn cancel(ports: &impl Ports, tenant: &Tenant, user: &User, enrollment_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some(found) = ports.enrollments().enrollment(scope, enrollment_id).await? else {
            return Ok(Err(AssignRefusal::Unknown));
        };
        ports.courses().lock(scope, found.course_id).await?;
        // Their study waits too: the last lesson or a quiz must not complete it meanwhile.
        ports.enrollments().lock_study(scope, found.employee_id).await?;
        let Some(found) = ports.enrollments().enrollment(scope, enrollment_id).await? else {
            return Ok(Err(AssignRefusal::Unknown));
        };
        if found.completed_on.is_some() {
            return Ok(Err(AssignRefusal::Completed));
        }
        if found.cancelled_on.is_some() {
            return Ok(Ok(()));
        }
        ports
            .enrollments()
            .cancel(scope, enrollment_id, tenancy::today())
            .await?;
        let meta = json!({ "enrollment_id": enrollment_id, "employee_id": found.employee_id });
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::EnrollmentCancelled,
            found.course_id,
            meta,
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Whether an assignment waits, unfinished, on an older version than `version`, for someone who
/// still works here.
fn behind(one: &Enrollment, version: &CourseVersion, everyone: &HashMap<u64, Person>) -> bool {
    one.version_id != version.id
        && one.completed_on.is_none()
        && one.cancelled_on.is_none()
        && everyone.get(&one.employee_id).is_some_and(|person| !person.has_left)
}

/// How many could be moved to the published version. None of an archived course, which is assigned
/// to nobody.
pub async fn movable(ports: &impl Ports, scope: TenantScope, course_id: u64) -> laravel::Result<u32> {
    let Ok((_, version)) = assignable(ports, scope, course_id).await? else {
        return Ok(0);
    };
    let everyone = people(ports, scope).await?;
    let waiting = latest(ports.enrollments().of_course(scope, course_id).await?)
        .into_iter()
        .filter(|one| behind(one, &version, &everyone))
        .count();

    Ok(u32::try_from(waiting).unwrap_or(u32::MAX))
}

/// Moves everyone unfinished on an older version to the published one, which `seen` numbers: a new
/// round from the start, with the same due date. What they did before stays as history. Says how
/// many were moved.
pub async fn move_learners(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64, seen: u32) -> Done<u32> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let (_, version) = match assignable(ports, scope, course_id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if version.number != seen {
            return Ok(Err(AssignRefusal::VersionChanged));
        }
        let everyone = people(ports, scope).await?;
        let rows = ports.enrollments().of_course(scope, course_id).await?;
        let mut waiting = latest(rows.clone());
        waiting.retain(|one| behind(one, &version, &everyone));
        // One order for whoever takes more than one person's turn.
        waiting.sort_by_key(|one| one.employee_id);
        let today = tenancy::today();
        let mut moved = Vec::new();
        let mut closed = 0;
        for found in waiting {
            // Their study waits, and what they finished meanwhile stays finished.
            ports.enrollments().lock_study(scope, found.employee_id).await?;
            let Some(held) = ports
                .enrollments()
                .enrollment(scope, found.id)
                .await?
                .filter(|one| behind(one, &version, &everyone))
            else {
                continue;
            };
            let round = rows
                .iter()
                .filter(|one| one.employee_id == held.employee_id)
                .map(|one| one.round)
                .max()
                .unwrap_or(held.round)
                + 1;
            let id = ports
                .enrollments()
                .enroll(
                    scope,
                    NewEnrollment {
                        course_id,
                        version_id: version.id,
                        employee_id: held.employee_id,
                        round,
                        source: held.source,
                        assigned_on: held.assigned_on,
                        due_on: held.due_on,
                        assigned_by_sub: Some(user.sub.clone()),
                    },
                )
                .await?;
            // The due date is the same, so what was said about it is not said again.
            if let Some(on) = held.reminded_on {
                ports.enrollments().remind(scope, id, on).await?;
            }
            if let Some(on) = held.escalated_on {
                ports.enrollments().escalate(scope, id, on).await?;
            }
            ports.enrollments().replace(scope, held.id, id, today).await?;
            closed += close_open_attempts(ports, scope, held.id).await?;
            if let Some(person) = everyone.get(&held.employee_id) {
                tell_moved(ports, tenant, person, &version, id, held.due_on).await?;
            }
            moved.push(held.employee_id);
        }
        if !moved.is_empty() {
            let meta = json!({ "version_id": version.id, "employee_ids": moved, "attempts_closed": closed });
            note(ports, tenant, Some(user), AuditAction::LearnersMoved, course_id, meta).await?;
        }

        Ok(Ok(u32::try_from(moved.len()).unwrap_or(u32::MAX)))
    })
    .await
}

/// Ends the quiz attempts still running on an enrolment that is left behind, and counts them.
async fn close_open_attempts(ports: &impl Ports, scope: TenantScope, enrollment_id: u64) -> laravel::Result<u32> {
    let mut closed = 0;
    for attempt in ports.quizzes().attempts(scope, &[enrollment_id]).await? {
        if attempt.status != AttemptStatus::Open {
            continue;
        }
        let closing = Closing {
            status: AttemptStatus::Expired,
            at: laravel::now().timestamp(),
            answers: Vec::new(),
            correct: 0,
            passed: false,
        };
        closed += u32::from(ports.quizzes().close_attempt(scope, attempt.id, &closing).await?);
    }

    Ok(closed)
}

async fn tell_moved(
    ports: &impl Ports,
    tenant: &Tenant,
    person: &Person,
    version: &CourseVersion,
    enrollment_id: u64,
    due_on: Option<Date>,
) -> laravel::Result<()> {
    let Some(account) = person.user_id else {
        return Ok(());
    };
    let key = format!("lms:moved:{}:{}:{}", version.course_id, person.id, version.id);
    let by = due_on.map_or_else(String::new, |day| {
        format!(" Tenggatnya tetap {}.", policies::spoken_day(day))
    });
    let title = format!(
        "Kursus \"{}\" diperbarui. Anda mengulang dari awal pada versi terbaru.{by}",
        version.title
    );
    let link = format!("/lms/learning/{enrollment_id}");

    ports.team().notify(tenant, account, &key, &title, Some(&link)).await
}

/// Everyone enrolled on the course, with how far they are in their latest round; those taken back
/// are left out.
pub async fn enrollees(ports: &impl Ports, scope: TenantScope, course_id: u64) -> laravel::Result<Vec<Enrollee>> {
    let enrollments: Vec<Enrollment> = latest(ports.enrollments().of_course(scope, course_id).await?);
    let versions = ports.courses().versions(scope, course_id).await?;
    let version_ids: Vec<u64> = versions.iter().map(|version| version.id).collect();
    let totals: HashMap<u64, u32> = ports
        .courses()
        .lesson_counts(scope, &version_ids)
        .await?
        .into_iter()
        .collect();
    let ids: Vec<u64> = enrollments.iter().map(|one| one.id).collect();
    let mut progress: HashMap<u64, Vec<Progress>> = HashMap::new();
    for one in ports.enrollments().progress(scope, &ids).await? {
        progress.entry(one.enrollment_id).or_default().push(one);
    }
    let everyone = people(ports, scope).await?;
    let quizzes: HashMap<u64, Quiz> = ports
        .quizzes()
        .quizzes(scope, &version_ids)
        .await?
        .into_iter()
        .map(|quiz| (quiz.version_id, quiz))
        .collect();
    let mut attempts: HashMap<u64, Vec<Attempt>> = HashMap::new();
    for one in ports.quizzes().attempts(scope, &ids).await? {
        attempts.entry(one.enrollment_id).or_default().push(one);
    }
    let mut certificates: HashMap<u64, Certificate> = ports
        .certificates()
        .of_enrollments(scope, &ids)
        .await?
        .into_iter()
        .map(|one| (one.enrollment_id, one))
        .collect();

    Ok(enrollments
        .into_iter()
        .map(|enrollment| {
            let own = progress.remove(&enrollment.id).unwrap_or_default();
            Enrollee {
                person: everyone.get(&enrollment.employee_id).cloned(),
                version_number: versions
                    .iter()
                    .find(|version| version.id == enrollment.version_id)
                    .map_or(0, |version| version.number),
                done: u32::try_from(own.iter().filter(|one| one.completed_on.is_some()).count()).unwrap_or(u32::MAX),
                total: totals.get(&enrollment.version_id).copied().unwrap_or(0),
                seconds: own.iter().map(|one| one.seconds).sum(),
                started: !own.is_empty(),
                quiz: quizzes.get(&enrollment.version_id).map(|quiz| {
                    let own = attempts.remove(&enrollment.id).unwrap_or_default();
                    policies::quiz_standing(quiz.settings, &own, enrollment.extra_attempts)
                }),
                certificate: certificates.remove(&enrollment.id),
                enrollment,
            }
        })
        .collect())
}
