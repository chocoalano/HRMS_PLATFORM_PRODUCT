//! What learning does on its own each day: ends quiz attempts that ran out, assigns a course again
//! before its certificate runs out, reminds whoever's due date is near, and tells the manager and
//! L&D once about what is late. Run twice, nothing happens twice; nobody is chased who has left, has
//! not started, or may not sign in.

use std::collections::HashMap;

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::assign_courses::{assigned, latest, people, tell};
use super::take_quiz;
use crate::domains::lms::application::ports::{Journal, Ports, Team};
use crate::domains::lms::domain::repositories::{CertificateRepository, CourseRepository, EnrollmentRepository};
use crate::domains::lms::domain::{
    AuditAction, AuditEntry, Certificate, Course, Enrollment, NewEnrollment, Source, policies,
};
use crate::domains::organization::{Person, ReportingLine, manage_reporting, manager_on};
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Where the manager and L&D follow who is late.
pub const REPORTS_LINK: &str = "/lms/reports";

/// Days to finish a course assigned again after its certificate already ran out, when the course
/// sets none of its own.
const LATE_RENEWAL_DAYS: u32 = 30;

/// What one run did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chased {
    pub expired: u32,
    pub renewed: u32,
    pub reminded: u32,
    pub escalated: u32,
}

pub async fn run(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Chased> {
    let scope = TenantScope::of(tenant);
    let expired = take_quiz::expire_all(ports, tenant).await?;
    // Read once for the whole run.
    let people = people(ports, scope).await?;
    let renewed = renew(ports, tenant, &people).await?;
    let (reminded, escalated) = remind(ports, tenant, people).await?;

    Ok(Chased {
        expired,
        renewed,
        reminded,
        escalated,
    })
}

/// Whether the course is to be assigned again for this certificate today.
fn renewable(course: &Course, certificate: &Certificate, today: Date) -> bool {
    !course.archived
        && course.published_version_id.is_some()
        && certificate.expires_on.is_some_and(|expires_on| {
            let renew_days = course.settings.renew_days;
            let ahead = policies::renewal_window(certificate.issued_on, expires_on, renew_days);
            policies::renewal_due(expires_on, ahead, today)
        })
}

/// Assigns the course again to whoever's certificate is running out, once per certificate.
async fn renew(ports: &impl Ports, tenant: &Tenant, people: &HashMap<u64, Person>) -> laravel::Result<u32> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let courses: HashMap<u64, Course> = ports
        .courses()
        .list(scope)
        .await?
        .into_iter()
        .map(|course| (course.id, course))
        .collect();
    let mut renewed = 0;
    for certificate in ports.certificates().to_renew(scope).await? {
        // Only what there is something to do about is taken hold of.
        let due = courses
            .get(&certificate.course_id)
            .is_some_and(|course| renewable(course, &certificate, today));
        let Some(person) = people
            .get(&certificate.employee_id)
            .filter(|person| due && person.here())
        else {
            continue;
        };
        let one = db::transaction(async |_| {
            ports.courses().lock(scope, certificate.course_id).await?;

            Box::pin(renew_one(ports, tenant, &certificate, person, today)).await
        })
        .await?;
        renewed += u32::from(one);
    }

    Ok(renewed)
}

async fn renew_one(
    ports: &impl Ports,
    tenant: &Tenant,
    certificate: &Certificate,
    person: &Person,
    today: Date,
) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    // Read again under the course's lock: another run may have done it.
    let still = ports
        .certificates()
        .find(scope, certificate.id)
        .await?
        .is_some_and(|one| one.renewed_on.is_none());
    let Some(course) = ports.courses().find(scope, certificate.course_id).await? else {
        return Ok(false);
    };
    // Looked at again another day: an archived course may be taken up again.
    if !still || !renewable(&course, certificate, today) {
        return Ok(false);
    }
    let (Some(expires_on), Some(version)) = (certificate.expires_on, course.published_version_id) else {
        return Ok(false);
    };
    let Some(version) = ports.courses().version(scope, version).await? else {
        return Ok(false);
    };
    let rounds: Vec<Enrollment> = ports
        .enrollments()
        .of_course(scope, course.id)
        .await?
        .into_iter()
        .filter(|one| one.employee_id == person.id)
        .collect();
    let earned = rounds
        .iter()
        .find(|one| one.id == certificate.enrollment_id)
        .map_or(0, |one| one.round);
    let newest = rounds.iter().map(|one| one.round).max().unwrap_or(earned);
    ports.certificates().renewed(scope, certificate.id, today).await?;
    // A later round is there already, whether open, done or taken back.
    if newest > earned {
        return Ok(false);
    }
    let due_on = if expires_on >= today {
        Some(expires_on)
    } else {
        policies::due_on(today, course.settings.due_days.or(Some(LATE_RENEWAL_DAYS)))
    };
    let round = newest + 1;
    let id = ports
        .enrollments()
        .enroll(
            scope,
            NewEnrollment {
                course_id: course.id,
                version_id: version.id,
                employee_id: person.id,
                round,
                source: Source::Renewal,
                assigned_on: today,
                due_on,
                assigned_by_sub: None,
            },
        )
        .await?;
    tell(ports, tenant, person, &version.title, (course.id, id, round), due_on).await?;
    assigned(ports, tenant, None, &version, &[person.id]).await?;

    Ok(true)
}

/// Someone who can be told something: working here, started, and able to sign in.
fn reachable(person: &Person) -> Option<u64> {
    person.user_id.filter(|_| person.here() && !person.suspended)
}

struct Office {
    people: HashMap<u64, Person>,
    lines: Vec<ReportingLine>,
    today: Date,
}

/// What there is to say about an enrolment today, if anything: about whom, its due date, and
/// whether it is late or only near.
fn owed<'a>(office: &'a Office, enrollment: &Enrollment) -> Option<(&'a Person, Date, AuditAction)> {
    if enrollment.completed_on.is_some() || enrollment.cancelled_on.is_some() {
        return None;
    }
    let due_on = enrollment.due_on?;
    // Whoever is gone, has not started or may not sign in is asked for nothing.
    let person = office
        .people
        .get(&enrollment.employee_id)
        .filter(|person| person.here() && !person.suspended)?;
    let days = policies::days_until(office.today, due_on);
    if days < 0 && enrollment.escalated_on.is_none() {
        return Some((person, due_on, AuditAction::Escalated));
    }
    let near = (0..=policies::DUE_SOON_DAYS).contains(&days)
        && enrollment.reminded_on.is_none()
        && enrollment.assigned_on < office.today
        && reachable(person).is_some();

    near.then_some((person, due_on, AuditAction::Reminded))
}

async fn remind(ports: &impl Ports, tenant: &Tenant, people: HashMap<u64, Person>) -> laravel::Result<(u32, u32)> {
    let scope = TenantScope::of(tenant);
    let office = Office {
        people,
        lines: manage_reporting::lines(ports.organization(), scope).await?,
        today: tenancy::today(),
    };
    let (mut reminded, mut escalated) = (0, 0);
    for enrollment in latest(ports.enrollments().all(scope).await?) {
        // Only what there is something to say about is taken hold of.
        if owed(&office, &enrollment).is_none() {
            continue;
        }
        let one = db::transaction(async |_| {
            ports.enrollments().lock_study(scope, enrollment.employee_id).await?;

            Box::pin(chase(ports, tenant, &office, enrollment.id)).await
        })
        .await?;
        match one {
            Some(AuditAction::Reminded) => reminded += 1,
            Some(AuditAction::Escalated) => escalated += 1,
            _ => {}
        }
    }

    Ok((reminded, escalated))
}

/// What is to be said about one unfinished enrolment today, said and noted.
async fn chase(
    ports: &impl Ports,
    tenant: &Tenant,
    office: &Office,
    enrollment_id: u64,
) -> laravel::Result<Option<AuditAction>> {
    let scope = TenantScope::of(tenant);
    // Read again under the learner's lock: it may be done, taken back or said already.
    let Some(enrollment) = ports.enrollments().enrollment(scope, enrollment_id).await? else {
        return Ok(None);
    };
    let Some((person, due_on, action)) = owed(office, &enrollment) else {
        return Ok(None);
    };
    let Some(version) = ports.courses().version(scope, enrollment.version_id).await? else {
        return Ok(None);
    };
    let (title, day) = (&version.title, policies::spoken_day(due_on));
    let link = format!("/lms/learning/{enrollment_id}");
    if matches!(action, AuditAction::Escalated) {
        ports.enrollments().escalate(scope, enrollment_id, office.today).await?;
        if let Some(account) = reachable(person) {
            let key = format!("lms:overdue:{enrollment_id}:{due_on}");
            let said = format!("Kursus \"{title}\" sudah lewat tenggat {day}.");
            ports.team().notify(tenant, account, &key, &said, Some(&link)).await?;
        }
        // The manager and L&D are told the same; whoever is both is told once.
        let key = format!("lms:escalated:{enrollment_id}:{due_on}");
        let said = format!("{} belum menyelesaikan \"{title}\", tenggatnya {day}.", person.name);
        let manager = manager_on(&office.lines, person.id, office.today)
            .and_then(|id| office.people.get(&id))
            .and_then(reachable);
        if let Some(account) = manager {
            ports
                .team()
                .notify(tenant, account, &key, &said, Some(REPORTS_LINK))
                .await?;
        }
        let except: Vec<u64> = person.user_id.into_iter().collect();
        ports
            .team()
            .notify_keepers(tenant, &except, &key, &said, Some(REPORTS_LINK))
            .await?;
    } else {
        let Some(account) = reachable(person) else {
            return Ok(None);
        };
        ports.enrollments().remind(scope, enrollment_id, office.today).await?;
        // Taken back and given again with the same due date, it is news again.
        let key = format!("lms:due:{enrollment_id}:{}:{due_on}", enrollment.assigned_on);
        let said = format!("Kursus \"{title}\" harus selesai paling lambat {day}.");
        ports.team().notify(tenant, account, &key, &said, Some(&link)).await?;
    }
    let entry = AuditEntry {
        action,
        subject: format!("lms_enrollment:{enrollment_id}"),
        meta: json!({ "enrollment_id": enrollment_id, "employee_id": person.id }),
    };
    ports.journal().audit(tenant, None, entry).await?;

    Ok(Some(action))
}
