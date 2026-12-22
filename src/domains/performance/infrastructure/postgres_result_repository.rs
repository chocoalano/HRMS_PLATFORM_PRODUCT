//! The committee, the figures kept of each person and every change made to them, in PostgreSQL. The
//! sheet, what the person answered and each reason are encrypted.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    PerformanceCalibration as CalibrationRow, PerformanceCommitteeMember as CommitteeRow,
    PerformanceResult as ResultRow,
};
use crate::domains::performance::domain::repositories::ResultRepository;
use crate::domains::performance::domain::{
    Calibration, CommitteeMember, Decimal, Level, NewCalibration, NewResult, ResultRecord,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresResultRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

fn stored(score: Option<Decimal>) -> Option<i64> {
    score.map(Decimal::raw)
}

impl ResultRepository for PostgresResultRepository {
    async fn committee(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<CommitteeMember>> {
        let rows = CommitteeRow::query()
            .filter(CommitteeRow::tenant_id.eq(scope.id()) & CommitteeRow::cycle_id.eq(cycle_id))
            .order_by(CommitteeRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(CommitteeMember::from).collect())
    }

    async fn committees_of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<CommitteeMember>> {
        let rows = CommitteeRow::query()
            .filter(CommitteeRow::tenant_id.eq(scope.id()) & CommitteeRow::employee_id.eq(employee_id))
            .order_by(CommitteeRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(CommitteeMember::from).collect())
    }

    async fn save_member(&self, scope: TenantScope, member: &CommitteeMember) -> laravel::Result<()> {
        self.remove_member(scope, member.cycle_id, member.employee_id).await?;
        create!(CommitteeRow {
            tenant_id: scope.id(),
            cycle_id: member.cycle_id,
            employee_id: member.employee_id,
            member_sub: member.member_sub.clone(),
            all_departments: member.departments.is_none(),
            departments: Json(member.departments.clone().unwrap_or_default()),
        })
        .await?;

        Ok(())
    }

    async fn remove_member(&self, scope: TenantScope, cycle_id: u64, employee_id: u64) -> laravel::Result<()> {
        CommitteeRow::query()
            .filter(
                CommitteeRow::tenant_id.eq(scope.id())
                    & CommitteeRow::cycle_id.eq(cycle_id)
                    & CommitteeRow::employee_id.eq(employee_id),
            )
            .delete()
            .await?;

        Ok(())
    }

    async fn results(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<ResultRecord>> {
        let rows = ResultRow::query()
            .filter(ResultRow::tenant_id.eq(scope.id()) & ResultRow::cycle_id.eq(cycle_id))
            .order_by(ResultRow::id.asc())
            .get()
            .await?;

        rows.into_iter().map(ResultRecord::try_from).collect()
    }

    async fn result(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> laravel::Result<Option<ResultRecord>> {
        let row = ResultRow::query()
            .filter(
                ResultRow::tenant_id.eq(scope.id())
                    & ResultRow::cycle_id.eq(cycle_id)
                    & ResultRow::employee_id.eq(employee_id),
            )
            .first()
            .await?;

        row.map(ResultRecord::try_from).transpose()
    }

    async fn add_result(&self, scope: TenantScope, cycle_id: u64, new: NewResult) -> laravel::Result<()> {
        create!(ResultRow {
            tenant_id: scope.id(),
            cycle_id: cycle_id,
            employee_id: new.employee_id,
            department: new.department,
            plan_version: whole(new.plan_version),
            kpi_score: stored(new.kpi),
            competency_score: stored(new.competency),
            raw_score: stored(new.raw),
            potential: new.potential,
            revision: 0,
            sheet: serde_json::to_string(&new.sheet)?,
        })
        .await?;

        Ok(())
    }

    async fn calibrate(
        &self,
        scope: TenantScope,
        id: u64,
        score: Option<Decimal>,
        potential: Option<Level>,
        revision: u32,
    ) -> laravel::Result<()> {
        let held = ResultRow::tenant_id.eq(scope.id()) & ResultRow::id.eq(id);
        update!(ResultRow::query().filter(held) {
            calibrated_score: stored(score),
            calibrated_potential: potential,
            revision: whole(revision),
        })
        .await?;

        Ok(())
    }

    async fn publish(&self, scope: TenantScope, id: u64, box_number: Option<u8>, on: Date) -> laravel::Result<()> {
        let held = ResultRow::tenant_id.eq(scope.id()) & ResultRow::id.eq(id);
        update!(ResultRow::query().filter(held) {
            box_number: box_number.map(i32::from),
            published_on: Some(on),
        })
        .await?;

        Ok(())
    }

    async fn acknowledge(&self, scope: TenantScope, id: u64, on: Date, response: Option<&str>) -> laravel::Result<()> {
        let held = ResultRow::tenant_id.eq(scope.id()) & ResultRow::id.eq(id);
        update!(ResultRow::query().filter(held) {
            acknowledged_on: Some(on),
            response: response.map(str::to_owned),
        })
        .await?;

        Ok(())
    }

    async fn add_calibration(&self, scope: TenantScope, cycle_id: u64, new: NewCalibration) -> laravel::Result<()> {
        create!(CalibrationRow {
            tenant_id: scope.id(),
            cycle_id: cycle_id,
            employee_id: new.employee_id,
            by_employee_id: new.by_employee_id,
            by_sub: new.by_sub,
            score_before: stored(new.score_before),
            score_after: stored(new.score_after),
            potential_before: new.potential_before,
            potential_after: new.potential_after,
            reason: new.reason,
            made_on: new.made_on,
        })
        .await?;

        Ok(())
    }

    async fn calibrations(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> laravel::Result<Vec<Calibration>> {
        let rows = CalibrationRow::query()
            .filter(
                CalibrationRow::tenant_id.eq(scope.id())
                    & CalibrationRow::cycle_id.eq(cycle_id)
                    & CalibrationRow::employee_id.eq(employee_id),
            )
            .order_by(CalibrationRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Calibration::from).collect())
    }
}
