//! Who a course is assigned to, and how far they are, in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::records::{
    IDS_PER_QUERY, LmsAssignmentRule as RuleRow, LmsEnrollment as EnrollmentRow, LmsLessonProgress as ProgressRow,
};
use crate::domains::lms::domain::repositories::EnrollmentRepository;
use crate::domains::lms::domain::{AssignmentRule, Enrollment, NewEnrollment, Progress, RuleTarget};
use crate::shared::tenancy::TenantScope;

pub struct PostgresEnrollmentRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

fn rules(rows: Vec<RuleRow>) -> Vec<AssignmentRule> {
    rows.into_iter().map(AssignmentRule::from).collect()
}

fn enrollments(rows: Vec<EnrollmentRow>) -> Vec<Enrollment> {
    rows.into_iter().map(Enrollment::from).collect()
}

impl EnrollmentRepository for PostgresEnrollmentRepository {
    async fn rules(&self, scope: TenantScope, course_id: u64) -> laravel::Result<Vec<AssignmentRule>> {
        let rows = RuleRow::query()
            .filter(RuleRow::tenant_id.eq(scope.id()) & RuleRow::course_id.eq(course_id))
            .order_by(RuleRow::id.asc())
            .get()
            .await?;

        Ok(rules(rows))
    }

    async fn all_rules(&self, scope: TenantScope) -> laravel::Result<Vec<AssignmentRule>> {
        let rows = RuleRow::query()
            .filter(RuleRow::tenant_id.eq(scope.id()))
            .order_by(RuleRow::id.asc())
            .get()
            .await?;

        Ok(rules(rows))
    }

    async fn rule(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<AssignmentRule>> {
        let row = RuleRow::query()
            .filter(RuleRow::tenant_id.eq(scope.id()) & RuleRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(AssignmentRule::from))
    }

    async fn add_rule(
        &self,
        scope: TenantScope,
        course_id: u64,
        target: &RuleTarget,
        created_by_sub: &str,
    ) -> laravel::Result<u64> {
        let row = create!(RuleRow {
            tenant_id: scope.id(),
            course_id: course_id,
            kind: target.kind().as_str().to_owned(),
            value: target.value().to_owned(),
            joined_since: match target {
                RuleTarget::NewHire { since } => Some(*since),
                _ => None,
            },
            created_by_sub: created_by_sub.to_owned(),
        })
        .await?;

        Ok(row.id)
    }

    async fn remove_rule(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        RuleRow::query()
            .filter(RuleRow::tenant_id.eq(scope.id()) & RuleRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn enrollment(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Enrollment>> {
        let row = EnrollmentRow::query()
            .filter(EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Enrollment::from))
    }

    async fn of_course(&self, scope: TenantScope, course_id: u64) -> laravel::Result<Vec<Enrollment>> {
        let rows = EnrollmentRow::query()
            .filter(EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::course_id.eq(course_id))
            .order_by(EnrollmentRow::id.asc())
            .get()
            .await?;

        Ok(enrollments(rows))
    }

    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Enrollment>> {
        let rows = EnrollmentRow::query()
            .filter(EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::employee_id.eq(employee_id))
            .order_by(EnrollmentRow::id.asc())
            .get()
            .await?;

        Ok(enrollments(rows))
    }

    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<Enrollment>> {
        let rows = EnrollmentRow::query()
            .filter(EnrollmentRow::tenant_id.eq(scope.id()))
            .order_by(EnrollmentRow::id.asc())
            .get()
            .await?;

        Ok(enrollments(rows))
    }

    async fn enroll(&self, scope: TenantScope, new: NewEnrollment) -> laravel::Result<u64> {
        let row = create!(EnrollmentRow {
            tenant_id: scope.id(),
            course_id: new.course_id,
            version_id: new.version_id,
            employee_id: new.employee_id,
            round: whole(new.round),
            source: new.source.as_str().to_owned(),
            assigned_on: new.assigned_on,
            due_on: new.due_on,
            assigned_by_sub: new.assigned_by_sub,
            completed_on: None,
            cancelled_on: None,
            extra_attempts: 0,
            reminded_on: None,
            escalated_on: None,
        })
        .await?;

        Ok(row.id)
    }

    async fn reinstate(
        &self,
        scope: TenantScope,
        id: u64,
        assigned_on: Date,
        due_on: Option<Date>,
        by_sub: &str,
    ) -> laravel::Result<()> {
        let held = EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id);
        update!(EnrollmentRow::query().filter(held) {
            assigned_on: assigned_on,
            due_on: due_on,
            assigned_by_sub: Some(by_sub.to_owned()),
            cancelled_on: None,
            reminded_on: None,
            escalated_on: None,
        })
        .await?;

        Ok(())
    }

    async fn cancel(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<()> {
        let held = EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id);
        update!(EnrollmentRow::query().filter(held) { cancelled_on: Some(on) }).await?;

        Ok(())
    }

    async fn replace(&self, scope: TenantScope, id: u64, to: u64, on: Date) -> laravel::Result<()> {
        let held = EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id);
        update!(EnrollmentRow::query().filter(held) {
            cancelled_on: Some(on),
            moved_to_id: Some(to),
        })
        .await?;

        Ok(())
    }

    async fn grant_attempt(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let held = EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id);
        let Some(row) = EnrollmentRow::query().filter(held).first().await? else {
            return Ok(());
        };
        let held = EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id);
        update!(EnrollmentRow::query().filter(held) {
            extra_attempts: row.extra_attempts.saturating_add(1),
        })
        .await?;

        Ok(())
    }

    async fn remind(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<()> {
        let held = EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id);
        update!(EnrollmentRow::query().filter(held) { reminded_on: Some(on) }).await?;

        Ok(())
    }

    async fn escalate(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<()> {
        let held = EnrollmentRow::tenant_id.eq(scope.id()) & EnrollmentRow::id.eq(id);
        update!(EnrollmentRow::query().filter(held) { escalated_on: Some(on) }).await?;

        Ok(())
    }

    async fn complete(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<bool> {
        let held = EnrollmentRow::tenant_id.eq(scope.id())
            & EnrollmentRow::id.eq(id)
            & EnrollmentRow::completed_on.is_null()
            & EnrollmentRow::cancelled_on.is_null();
        let changed = update!(EnrollmentRow::query().filter(held) { completed_on: Some(on) }).await?;

        Ok(changed > 0)
    }

    async fn progress(&self, scope: TenantScope, enrollment_ids: &[u64]) -> laravel::Result<Vec<Progress>> {
        let mut rows = Vec::new();
        for ids in enrollment_ids.chunks(IDS_PER_QUERY) {
            rows.extend(
                ProgressRow::query()
                    .filter(ProgressRow::tenant_id.eq(scope.id()) & ProgressRow::enrollment_id.is_in(ids.to_vec()))
                    .get()
                    .await?,
            );
        }
        rows.sort_by_key(|row| row.id);

        Ok(rows.into_iter().map(Progress::from).collect())
    }

    async fn lock_study(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<()> {
        let key = format!("lms_study:{}:{employee_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn last_beat(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Option<Timestamp>> {
        let row = ProgressRow::query()
            .filter(ProgressRow::tenant_id.eq(scope.id()) & ProgressRow::employee_id.eq(employee_id))
            .order_by(ProgressRow::last_beat_at.desc())
            .first()
            .await?;

        Ok(row.map(|row| row.last_beat_at))
    }

    async fn beat(
        &self,
        scope: TenantScope,
        employee_id: u64,
        enrollment_id: u64,
        lesson_id: u64,
        seconds: u32,
        now: Timestamp,
        today: Date,
    ) -> laravel::Result<u32> {
        let held = || {
            ProgressRow::tenant_id.eq(scope.id())
                & ProgressRow::enrollment_id.eq(enrollment_id)
                & ProgressRow::lesson_id.eq(lesson_id)
        };
        let Some(row) = ProgressRow::query().filter(held()).first().await? else {
            create!(ProgressRow {
                tenant_id: scope.id(),
                enrollment_id: enrollment_id,
                lesson_id: lesson_id,
                employee_id: employee_id,
                seconds: whole(seconds),
                last_beat_at: now,
                opened_on: today,
                completed_on: None,
            })
            .await?;

            return Ok(seconds);
        };
        let total = row.seconds.saturating_add(whole(seconds));
        update!(ProgressRow::query().filter(held()) {
            seconds: total,
            last_beat_at: now,
        })
        .await?;

        Ok(u32::try_from(total).unwrap_or(0))
    }

    async fn finish_lesson(
        &self,
        scope: TenantScope,
        enrollment_id: u64,
        lesson_id: u64,
        on: Date,
    ) -> laravel::Result<bool> {
        let held = || {
            ProgressRow::tenant_id.eq(scope.id())
                & ProgressRow::enrollment_id.eq(enrollment_id)
                & ProgressRow::lesson_id.eq(lesson_id)
        };
        let Some(row) = ProgressRow::query().filter(held()).first().await? else {
            return Ok(false);
        };
        if row.completed_on.is_none() {
            update!(ProgressRow::query().filter(held()) { completed_on: Some(on) }).await?;
        }

        Ok(true)
    }
}
