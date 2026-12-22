//! Certificates: given when a course is completed, read and printed by their owner and by whoever
//! keeps learning, and by nobody else.

use laravel::str;
use serde_json::json;

use super::assign_courses::people;
use super::study::Learner;
use crate::domains::lms::application::ports::{Journal, Ports, Team};
use crate::domains::lms::domain::repositories::{CertificateRepository, CourseRepository, QuizRepository};
use crate::domains::lms::domain::{
    AuditAction, AuditEntry, CERTIFICATE_ISSUED, Certificate, Enrollment, NewCertificate, policies,
};
use crate::shared::auth::User;
use crate::shared::files::pdf::{self, Centred, Paper};
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Where a person's certificates are listed.
pub const CERTIFICATES_LINK: &str = "/lms/certificates";

/// Gives the certificate of an enrolment that was just completed, when its course gives one. Call it
/// in the transaction that completes it.
pub(super) async fn issue(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    enrollment: &Enrollment,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let (Some(course), Some(version)) = (
        ports.courses().find(scope, enrollment.course_id).await?,
        ports.courses().version(scope, enrollment.version_id).await?,
    ) else {
        return Ok(());
    };
    if !course.settings.certificate {
        return Ok(());
    }
    let Some(person) = people(ports, scope).await?.remove(&enrollment.employee_id) else {
        return Ok(());
    };
    let score = ports
        .quizzes()
        .attempts(scope, &[enrollment.id])
        .await?
        .iter()
        .filter(|one| one.passed)
        .map(|one| policies::percent(one.correct, one.total))
        .max();
    let issued_on = tenancy::today();
    let expires_on = policies::expires_on(issued_on, course.settings.validity_months);
    let serial = policies::serial(&str::random(policies::SERIAL_LENGTH)).expect("sixteen letters and digits");
    let id = ports
        .certificates()
        .add(
            scope,
            NewCertificate {
                serial,
                enrollment_id: enrollment.id,
                course_id: course.id,
                version_id: version.id,
                employee_id: person.id,
                employee_name: person.name.clone(),
                employee_number: person.number.clone(),
                course_title: version.title.clone(),
                version_number: version.number,
                score,
                issued_on,
                expires_on,
            },
        )
        .await?;
    // The serial stays out of the trail and the events: whoever has it can tell it apart.
    let meta = json!({
        "certificate_id": id,
        "enrollment_id": enrollment.id,
        "employee_id": person.id,
        "course_id": course.id,
        "version_id": version.id,
        "expires_on": expires_on.map(|day| day.to_string()),
    });
    let subject = format!("lms_certificate:{id}");
    ports
        .journal()
        .audit(
            tenant,
            Some(user),
            AuditEntry {
                action: AuditAction::CertificateIssued,
                subject: subject.clone(),
                meta: meta.clone(),
            },
        )
        .await?;
    ports
        .journal()
        .publish(tenant, Some(user), CERTIFICATE_ISSUED, &subject, meta)
        .await?;
    if let Some(account) = person.user_id {
        let title = format!("Sertifikat \"{}\" sudah terbit.", version.title);
        let key = format!("lms:certificate:{id}");
        ports
            .team()
            .notify(tenant, account, &key, &title, Some(CERTIFICATES_LINK))
            .await?;
    }

    Ok(())
}

/// Whether the certificate may be shown to them.
fn theirs(learner: &Learner, certificate: &Certificate) -> bool {
    learner.manages || learner.employee_id == Some(certificate.employee_id)
}

/// The person's own, the newest first.
pub async fn mine(ports: &impl Ports, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Certificate>> {
    ports.certificates().of_employee(scope, employee_id).await
}

/// The certificate with this serial number, typed with or without its dashes. To anyone who may not
/// see it, it is as if there were none.
pub async fn lookup(
    ports: &impl Ports,
    scope: TenantScope,
    learner: &Learner,
    typed: &str,
) -> laravel::Result<Option<Certificate>> {
    let Some(serial) = policies::serial(typed) else {
        return Ok(None);
    };

    Ok(ports
        .certificates()
        .by_serial(scope, &serial)
        .await?
        .filter(|certificate| theirs(learner, certificate)))
}

/// The certificate as a PDF, when it may be theirs to have. Every download is kept.
pub async fn file(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    learner: &Learner,
    certificate_id: u64,
) -> laravel::Result<Option<(Certificate, Vec<u8>)>> {
    let scope = TenantScope::of(tenant);
    let Some(certificate) = ports
        .certificates()
        .find(scope, certificate_id)
        .await?
        .filter(|certificate| theirs(learner, certificate))
    else {
        return Ok(None);
    };
    let entry = AuditEntry {
        action: AuditAction::CertificateDownloaded,
        subject: format!("lms_certificate:{}", certificate.id),
        meta: json!({ "certificate_id": certificate.id, "employee_id": certificate.employee_id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;
    let contents = printed(&tenant.name, &certificate);

    Ok(Some((certificate, contents)))
}

/// The certificate on one A4 sheet, on its side.
fn printed(company: &str, certificate: &Certificate) -> Vec<u8> {
    let line = |text: String, size: f32, bold: bool, space: f32| Centred {
        text,
        size,
        bold,
        space,
    };
    let score = certificate
        .score
        .map_or_else(String::new, |score| format!(" · Nilai kuis {score}%"));
    let holds = certificate.expires_on.map_or_else(
        || "Berlaku tanpa batas waktu".to_owned(),
        |day| format!("Berlaku sampai {}", policies::spoken_day(day)),
    );

    pdf::framed(
        Paper::Landscape,
        &[
            line("SERTIFIKAT".to_owned(), 34.0, true, 0.0),
            line("diberikan kepada".to_owned(), 12.0, false, 20.0),
            line(certificate.employee_name.clone(), 24.0, true, 10.0),
            line(certificate.employee_number.clone(), 10.0, false, 2.0),
            line("atas keberhasilan menyelesaikan".to_owned(), 12.0, false, 18.0),
            line(certificate.course_title.clone(), 18.0, true, 8.0),
            line(format!("Versi {}{score}", certificate.version_number), 10.0, false, 6.0),
            line(
                format!("Diterbitkan {} · {holds}", policies::spoken_day(certificate.issued_on)),
                11.0,
                false,
                24.0,
            ),
            line(format!("Nomor seri {}", certificate.serial), 12.0, true, 10.0),
            line(company.to_owned(), 12.0, false, 20.0),
        ],
    )
}
