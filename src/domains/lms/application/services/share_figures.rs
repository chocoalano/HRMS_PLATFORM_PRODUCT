//! What learning gives those who count the workforce: for each person and course, whether the latest
//! round was finished and when, the best score of the quiz, and the time studied in the period. It
//! is the learning report's own count, from the same enrolments. What was answered, the certificate's
//! serial number and the lesson's content are not here. Who reads it is told by `branch_access`, as
//! for every list of people.

use std::collections::{BTreeMap, HashMap};

use laravel::time::civil::Date;

use super::assign_courses::{latest, people};
use super::report_learning::best;
use crate::domains::lms::application::ports::Ports;
use crate::domains::lms::domain::repositories::{CourseRepository, EnrollmentRepository, QuizRepository};
use crate::domains::lms::domain::{CourseVersion, VersionStatus, policies};
use crate::shared::tenancy::{self, TenantScope, branch_access};

/// One person's latest round of one course.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnrollmentRow {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub branch_id: Option<u64>,
    pub branch: Option<String>,
    pub course_id: u64,
    pub course: String,
    pub assigned_on: Date,
    pub due_on: Option<Date>,
    pub completed_on: Option<Date>,
    /// `done`, `overdue`, `in_progress` or `not_started`, as of today; someone who has left is not late.
    pub status: &'static str,
    /// Whether the person no longer works here.
    pub left: bool,
    /// Time studied from `from` to `to`, by the day of each lesson's last heartbeat, on every round of
    /// the course the person was given.
    pub seconds: u64,
    /// The best finished attempt of the quiz, in percent.
    pub score: Option<u32>,
    pub attempts: u32,
}

/// The enrolments of those the request may see that were assigned by `to`.
pub async fn enrollments(
    ports: &impl Ports,
    scope: TenantScope,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<EnrollmentRow>> {
    let known = people(ports, scope).await?;
    let mut titles: BTreeMap<u64, CourseVersion> = BTreeMap::new();
    for version in ports.courses().all_versions(scope).await? {
        let better = titles.get(&version.course_id).is_none_or(|held| {
            let published = |one: &CourseVersion| one.status == VersionStatus::Published;
            (published(&version), version.number) > (published(held), held.number)
        });
        if better {
            titles.insert(version.course_id, version);
        }
    }
    let every: Vec<_> = ports
        .enrollments()
        .all(scope)
        .await?
        .into_iter()
        .filter(|one| branch_access::sees(one.employee_id) && known.contains_key(&one.employee_id))
        .collect();
    // Time spent on a version someone was since moved off is still time they spent learning.
    let studied: HashMap<u64, (u64, u64)> = every
        .iter()
        .filter(|one| one.cancelled_on.is_none() || one.moved_to_id.is_some())
        .map(|one| (one.id, (one.course_id, one.employee_id)))
        .collect();
    let ids: Vec<u64> = studied.keys().copied().collect();
    let mut seconds: HashMap<(u64, u64), u64> = HashMap::new();
    let mut started = std::collections::BTreeSet::new();
    for one in ports.enrollments().progress(scope, &ids).await? {
        started.insert(one.enrollment_id);
        let day = tenancy::date_of(one.last_beat_at);
        if let Some(key) = studied.get(&one.enrollment_id).filter(|_| (from..=to).contains(&day)) {
            *seconds.entry(*key).or_default() += u64::from(one.seconds);
        }
    }
    let rounds: Vec<_> = latest(every).into_iter().filter(|one| one.assigned_on <= to).collect();
    let round_ids: Vec<u64> = rounds.iter().map(|one| one.id).collect();
    let mut attempts: HashMap<u64, Vec<_>> = HashMap::new();
    for one in ports.quizzes().attempts(scope, &round_ids).await? {
        attempts.entry(one.enrollment_id).or_default().push(one);
    }
    let today = tenancy::today();

    Ok(rounds
        .into_iter()
        .filter_map(|one| {
            let person = known.get(&one.employee_id)?;
            let tried = attempts.get(&one.id).map(Vec::as_slice).unwrap_or_default();
            let due = one.due_on.filter(|_| person.here());

            Some(EnrollmentRow {
                employee_id: person.id,
                number: person.number.clone(),
                name: person.name.clone(),
                department: person.department.clone(),
                branch_id: person.branch_id,
                branch: person.branch.clone(),
                course_id: one.course_id,
                course: titles
                    .get(&one.course_id)
                    .map(|version| version.title.clone())
                    .unwrap_or_default(),
                assigned_on: one.assigned_on,
                due_on: one.due_on,
                completed_on: one.completed_on,
                status: policies::standing(one.completed_on.is_some(), started.contains(&one.id), due, today),
                left: person.has_left,
                seconds: seconds
                    .get(&(one.course_id, one.employee_id))
                    .copied()
                    .unwrap_or_default(),
                score: best(tried),
                attempts: u32::try_from(tried.len()).unwrap_or(u32::MAX),
            })
        })
        .collect())
}
