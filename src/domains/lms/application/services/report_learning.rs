//! Learning reports. Whoever keeps learning sees the company; a manager sees those who answer to
//! them today. A certificate's serial number is only in the former's.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::time::civil::Date;
use serde_json::json;

use super::assign_courses::{latest, people};
use super::study::Learner;
use crate::domains::lms::application::ports::{Journal, Ports};
use crate::domains::lms::domain::repositories::{
    CertificateRepository, CourseRepository, EnrollmentRepository, QuizRepository,
};
use crate::domains::lms::domain::{
    Attempt, AttemptStatus, AuditAction, AuditEntry, Certificate, CourseVersion, Enrollment, VersionStatus, policies,
};
use crate::domains::organization::{Person, manage_reporting, manager_on};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Whose figures a person may see.
#[derive(Clone, Debug)]
pub struct Audience {
    pub company: bool,
    /// Those who answer to them today, for a manager.
    pub team: Vec<u64>,
}

impl Audience {
    pub fn includes(&self, employee_id: u64) -> bool {
        self.company || self.team.contains(&employee_id)
    }

    /// Nothing at all to report on.
    pub fn is_empty(&self) -> bool {
        !self.company && self.team.is_empty()
    }
}

pub async fn audience(ports: &impl Ports, scope: TenantScope, learner: &Learner) -> laravel::Result<Audience> {
    let mut team = Vec::new();
    if let Some(me) = learner.employee_id.filter(|_| !learner.manages) {
        let lines = manage_reporting::lines(ports.organization(), scope).await?;
        let today = tenancy::today();
        team = people(ports, scope)
            .await?
            .into_keys()
            .filter(|id| manager_on(&lines, *id, today) == Some(me))
            .collect();
    }

    Ok(Audience {
        company: learner.manages,
        team,
    })
}

#[derive(Clone, Debug)]
pub struct CourseRow {
    pub course_id: u64,
    pub title: String,
    pub assigned: u32,
    pub completed: u32,
    pub overdue: u32,
}

#[derive(Clone, Debug)]
pub struct QuizRow {
    pub course_id: u64,
    pub title: String,
    /// Enrolments with a finished attempt, and those of them that passed.
    pub takers: u32,
    pub passed: u32,
    pub attempts: u32,
    /// The mean of each one's best score, in percent.
    pub average: u32,
}

#[derive(Clone, Debug)]
pub struct PersonRow {
    pub employee_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub branch: Option<String>,
    pub left: bool,
    pub assigned: u32,
    pub completed: u32,
    pub overdue: u32,
    /// Time studied over everything they were ever assigned.
    pub seconds: u64,
}

#[derive(Clone, Debug, Default)]
pub struct DepartmentRow {
    pub department: Option<String>,
    pub people: u32,
    pub assigned: u32,
    pub completed: u32,
    pub seconds: u64,
}

/// One assignment: the evidence of who did what, and when.
#[derive(Clone, Debug)]
pub struct RecordRow {
    pub enrollment_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub branch: Option<String>,
    pub left: bool,
    pub course: String,
    pub version: u32,
    pub round: u32,
    pub status: &'static str,
    pub assigned_on: Date,
    pub due_on: Option<Date>,
    pub completed_on: Option<Date>,
    pub score: Option<u32>,
    pub attempts: u32,
    pub serial: Option<String>,
    pub expires_on: Option<Date>,
}

#[derive(Clone, Debug)]
pub struct ExpiryRow {
    pub certificate_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub course: String,
    pub issued_on: Date,
    pub expires_on: Date,
    /// Negative once it has run out.
    pub days: i32,
    /// The course was assigned again for it.
    pub reassigned: bool,
    pub serial: Option<String>,
}

#[derive(Default)]
pub struct Report {
    pub courses: Vec<CourseRow>,
    pub quizzes: Vec<QuizRow>,
    pub people: Vec<PersonRow>,
    pub departments: Vec<DepartmentRow>,
    pub records: Vec<RecordRow>,
    /// Certificates that have run out or will soon, the soonest first.
    pub expiring: Vec<ExpiryRow>,
}

struct Gathered {
    people: HashMap<u64, Person>,
    versions: HashMap<u64, CourseVersion>,
    /// What each course is called now.
    titles: BTreeMap<u64, String>,
    /// The audience's, every round, without those taken back.
    enrollments: Vec<Enrollment>,
    seconds: HashMap<u64, u64>,
    started: BTreeSet<u64>,
    attempts: HashMap<u64, Vec<Attempt>>,
    certificates: Vec<Certificate>,
}

async fn gather(ports: &impl Ports, scope: TenantScope, audience: &Audience) -> laravel::Result<Gathered> {
    let people = people(ports, scope).await?;
    let mut versions = HashMap::new();
    let mut newest: BTreeMap<u64, CourseVersion> = BTreeMap::new();
    for version in ports.courses().all_versions(scope).await? {
        let better = newest.get(&version.course_id).is_none_or(|held| {
            // The newest published one names the course; a draft only while nothing is.
            let published = |one: &CourseVersion| one.status == VersionStatus::Published;
            (published(&version), version.number) > (published(held), held.number)
        });
        if better {
            newest.insert(version.course_id, version.clone());
        }
        versions.insert(version.id, version);
    }
    let every = ports.enrollments().all(scope).await?;
    // Time spent on a version someone was since moved off is still time they spent learning.
    let left_behind: Vec<(u64, u64)> = every
        .iter()
        .filter(|one| one.moved_to_id.is_some() && audience.includes(one.employee_id))
        .map(|one| (one.id, one.employee_id))
        .collect();
    let enrollments: Vec<Enrollment> = every
        .into_iter()
        .filter(|one| one.cancelled_on.is_none() && audience.includes(one.employee_id))
        .filter(|one| people.contains_key(&one.employee_id))
        .collect();
    let ids: Vec<u64> = enrollments.iter().map(|one| one.id).collect();
    let owners: HashMap<u64, u64> = enrollments
        .iter()
        .map(|one| (one.id, one.employee_id))
        .chain(left_behind.iter().copied())
        .collect();
    let timed: Vec<u64> = owners.keys().copied().collect();
    let mut seconds: HashMap<u64, u64> = HashMap::new();
    let mut started = BTreeSet::new();
    for one in ports.enrollments().progress(scope, &timed).await? {
        started.insert(one.enrollment_id);
        if let Some(owner) = owners.get(&one.enrollment_id) {
            *seconds.entry(*owner).or_default() += u64::from(one.seconds);
        }
    }
    let mut attempts: HashMap<u64, Vec<Attempt>> = HashMap::new();
    for one in ports.quizzes().attempts(scope, &ids).await? {
        attempts.entry(one.enrollment_id).or_default().push(one);
    }
    let certificates = ports
        .certificates()
        .all(scope)
        .await?
        .into_iter()
        .filter(|one| audience.includes(one.employee_id))
        .collect();

    Ok(Gathered {
        people,
        titles: newest.into_iter().map(|(id, version)| (id, version.title)).collect(),
        versions,
        enrollments,
        seconds,
        started,
        attempts,
        certificates,
    })
}

pub(super) fn best(attempts: &[Attempt]) -> Option<u32> {
    attempts
        .iter()
        .filter(|one| one.status == AttemptStatus::Submitted)
        .map(|one| policies::percent(one.correct, one.total))
        .max()
}

fn overdue(enrollment: &Enrollment, today: Date) -> bool {
    enrollment.completed_on.is_none() && enrollment.due_on.is_some_and(|day| day < today)
}

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// Completion by course, person and department: each one's latest round, of those who work here.
fn completion(gathered: &Gathered, today: Date, report: &mut Report) {
    let mut courses: BTreeMap<u64, CourseRow> = BTreeMap::new();
    let mut persons: BTreeMap<u64, PersonRow> = BTreeMap::new();
    for one in latest(gathered.enrollments.clone()) {
        let Some(person) = gathered.people.get(&one.employee_id) else {
            continue;
        };
        let done = u32::from(one.completed_on.is_some());
        let late = u32::from(person.here() && overdue(&one, today));
        if person.here() {
            let row = courses.entry(one.course_id).or_insert_with(|| CourseRow {
                course_id: one.course_id,
                title: gathered.titles.get(&one.course_id).cloned().unwrap_or_default(),
                assigned: 0,
                completed: 0,
                overdue: 0,
            });
            row.assigned += 1;
            row.completed += done;
            row.overdue += late;
        }
        let row = persons.entry(person.id).or_insert_with(|| PersonRow {
            employee_id: person.id,
            name: person.name.clone(),
            number: person.number.clone(),
            department: person.department.clone(),
            branch: person.branch.clone(),
            left: person.has_left,
            assigned: 0,
            completed: 0,
            overdue: 0,
            seconds: gathered.seconds.get(&person.id).copied().unwrap_or_default(),
        });
        row.assigned += 1;
        row.completed += done;
        row.overdue += late;
    }
    let mut departments: BTreeMap<Option<String>, DepartmentRow> = BTreeMap::new();
    for one in persons.values() {
        if !gathered.people.get(&one.employee_id).is_some_and(Person::here) {
            continue;
        }
        let row = departments.entry(one.department.clone()).or_default();
        row.department.clone_from(&one.department);
        row.people += 1;
        row.assigned += one.assigned;
        row.completed += one.completed;
        row.seconds += one.seconds;
    }
    report.courses = courses.into_values().collect();
    report
        .courses
        .sort_by(|a, b| a.title.cmp(&b.title).then(a.course_id.cmp(&b.course_id)));
    report.people = persons.into_values().collect();
    report
        .people
        .sort_by(|a, b| a.name.cmp(&b.name).then(a.employee_id.cmp(&b.employee_id)));
    report.departments = departments.into_values().collect();
}

fn quizzes(gathered: &Gathered) -> Vec<QuizRow> {
    let mut courses: BTreeMap<u64, (QuizRow, u64)> = BTreeMap::new();
    for one in &gathered.enrollments {
        let Some(attempts) = gathered.attempts.get(&one.id) else {
            continue;
        };
        let finished = attempts.iter().filter(|one| one.status != AttemptStatus::Open).count();
        if finished == 0 {
            continue;
        }
        let (row, total) = courses.entry(one.course_id).or_insert_with(|| {
            let row = QuizRow {
                course_id: one.course_id,
                title: gathered.titles.get(&one.course_id).cloned().unwrap_or_default(),
                takers: 0,
                passed: 0,
                attempts: 0,
                average: 0,
            };
            (row, 0)
        });
        row.takers += 1;
        row.passed += u32::from(attempts.iter().any(|one| one.passed));
        row.attempts += count(finished);
        *total += u64::from(best(attempts).unwrap_or(0));
    }
    let mut rows: Vec<QuizRow> = courses
        .into_values()
        .map(|(mut row, total)| {
            row.average =
                u32::try_from((total + u64::from(row.takers) / 2) / u64::from(row.takers.max(1))).unwrap_or_default();
            row
        })
        .collect();
    rows.sort_by(|a, b| a.title.cmp(&b.title).then(a.course_id.cmp(&b.course_id)));

    rows
}

fn records(gathered: &Gathered, audience: &Audience, today: Date) -> Vec<RecordRow> {
    let certificates: HashMap<u64, &Certificate> = gathered
        .certificates
        .iter()
        .map(|one| (one.enrollment_id, one))
        .collect();
    let mut rows: Vec<RecordRow> = gathered
        .enrollments
        .iter()
        .filter_map(|one| {
            let person = gathered.people.get(&one.employee_id)?;
            let version = gathered.versions.get(&one.version_id)?;
            let attempts = gathered.attempts.get(&one.id).map(Vec::as_slice).unwrap_or_default();
            let certificate = certificates.get(&one.id);
            let started = gathered.started.contains(&one.id);
            // Whoever is not here is not late, and is only as far as they got.
            let due = one.due_on.filter(|_| person.here());
            let status = policies::standing(one.completed_on.is_some(), started, due, today);

            Some(RecordRow {
                enrollment_id: one.id,
                name: person.name.clone(),
                number: person.number.clone(),
                department: person.department.clone(),
                branch: person.branch.clone(),
                left: person.has_left,
                course: version.title.clone(),
                version: version.number,
                round: one.round,
                status,
                assigned_on: one.assigned_on,
                due_on: one.due_on,
                completed_on: one.completed_on,
                score: best(attempts),
                attempts: count(attempts.len()),
                serial: certificate
                    .filter(|_| audience.company)
                    .map(|certificate| certificate.serial.clone()),
                expires_on: certificate.and_then(|certificate| certificate.expires_on),
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then(a.course.cmp(&b.course))
            .then(a.round.cmp(&b.round))
            .then(a.enrollment_id.cmp(&b.enrollment_id))
    });

    rows
}

/// The newest certificate of each person on each course, when it has run out or soon will.
fn expiring(gathered: &Gathered, audience: &Audience, today: Date) -> Vec<ExpiryRow> {
    let mut newest: HashMap<(u64, u64), &Certificate> = HashMap::new();
    for one in &gathered.certificates {
        let key = (one.course_id, one.employee_id);
        if newest.get(&key).is_none_or(|held| held.id < one.id) {
            newest.insert(key, one);
        }
    }
    let mut rows: Vec<ExpiryRow> = newest
        .into_values()
        .filter_map(|one| {
            let expires_on = one.expires_on?;
            let days = policies::days_until(today, expires_on);
            let person = gathered.people.get(&one.employee_id).filter(|person| person.here())?;

            (days <= policies::EXPIRING_DAYS).then(|| ExpiryRow {
                certificate_id: one.id,
                name: person.name.clone(),
                number: person.number.clone(),
                department: person.department.clone(),
                course: one.course_title.clone(),
                issued_on: one.issued_on,
                expires_on,
                days,
                reassigned: one.renewed_on.is_some(),
                serial: audience.company.then(|| one.serial.clone()),
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        a.expires_on
            .cmp(&b.expires_on)
            .then(a.certificate_id.cmp(&b.certificate_id))
    });

    rows
}

pub async fn report(ports: &impl Ports, scope: TenantScope, audience: &Audience) -> laravel::Result<Report> {
    if audience.is_empty() {
        return Ok(Report::default());
    }
    let gathered = gather(ports, scope, audience).await?;
    let today = tenancy::today();
    let mut report = Report {
        quizzes: quizzes(&gathered),
        records: records(&gathered, audience, today),
        expiring: expiring(&gathered, audience, today),
        ..Report::default()
    };
    completion(&gathered, today, &mut report);

    Ok(report)
}

/// Keeps that a report was downloaded.
pub async fn exported(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    audience: &Audience,
    section: &str,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action: AuditAction::ReportExported,
        subject: "lms".to_owned(),
        meta: json!({ "section": section, "scope": if audience.company { "company" } else { "team" } }),
    };

    ports.journal().audit(tenant, Some(user), entry).await
}
