//! Certificates, in PostgreSQL.

use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{IDS_PER_QUERY, LmsCertificate as CertificateRow};
use crate::domains::lms::domain::repositories::CertificateRepository;
use crate::domains::lms::domain::{Certificate, NewCertificate};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCertificateRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

fn certificates(rows: Vec<CertificateRow>) -> Vec<Certificate> {
    rows.into_iter().map(Certificate::from).collect()
}

impl CertificateRepository for PostgresCertificateRepository {
    async fn add(&self, scope: TenantScope, new: NewCertificate) -> laravel::Result<u64> {
        let row = create!(CertificateRow {
            tenant_id: scope.id(),
            serial: new.serial,
            enrollment_id: new.enrollment_id,
            course_id: new.course_id,
            version_id: new.version_id,
            employee_id: new.employee_id,
            employee_name: new.employee_name,
            employee_number: new.employee_number,
            course_title: new.course_title,
            version_number: whole(new.version_number),
            score: new.score.map(whole),
            issued_on: new.issued_on,
            expires_on: new.expires_on,
            renewed_on: None,
        })
        .await?;

        Ok(row.id)
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Certificate>> {
        let row = CertificateRow::query()
            .filter(CertificateRow::tenant_id.eq(scope.id()) & CertificateRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Certificate::from))
    }

    async fn by_serial(&self, scope: TenantScope, serial: &str) -> laravel::Result<Option<Certificate>> {
        let row = CertificateRow::query()
            .filter(CertificateRow::tenant_id.eq(scope.id()) & CertificateRow::serial.eq(serial.to_owned()))
            .first()
            .await?;

        Ok(row.map(Certificate::from))
    }

    async fn of_enrollments(&self, scope: TenantScope, enrollment_ids: &[u64]) -> laravel::Result<Vec<Certificate>> {
        let mut rows = Vec::new();
        for ids in enrollment_ids.chunks(IDS_PER_QUERY) {
            rows.extend(
                CertificateRow::query()
                    .filter(
                        CertificateRow::tenant_id.eq(scope.id()) & CertificateRow::enrollment_id.is_in(ids.to_vec()),
                    )
                    .get()
                    .await?,
            );
        }

        Ok(certificates(rows))
    }

    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Certificate>> {
        let rows = CertificateRow::query()
            .filter(CertificateRow::tenant_id.eq(scope.id()) & CertificateRow::employee_id.eq(employee_id))
            .order_by(CertificateRow::id.desc())
            .get()
            .await?;

        Ok(certificates(rows))
    }

    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<Certificate>> {
        let rows = CertificateRow::query()
            .filter(CertificateRow::tenant_id.eq(scope.id()))
            .order_by(CertificateRow::id.asc())
            .get()
            .await?;

        Ok(certificates(rows))
    }

    async fn to_renew(&self, scope: TenantScope) -> laravel::Result<Vec<Certificate>> {
        let rows = CertificateRow::query()
            .filter(
                CertificateRow::tenant_id.eq(scope.id())
                    & CertificateRow::expires_on.is_not_null()
                    & CertificateRow::renewed_on.is_null(),
            )
            .order_by(CertificateRow::id.asc())
            .get()
            .await?;

        Ok(certificates(rows))
    }

    async fn renewed(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<()> {
        let held = CertificateRow::tenant_id.eq(scope.id()) & CertificateRow::id.eq(id);
        update!(CertificateRow::query().filter(held) { renewed_on: Some(on) }).await?;

        Ok(())
    }
}
