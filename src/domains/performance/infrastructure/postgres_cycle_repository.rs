//! Cycles, who takes part and the competencies a cycle holds, in PostgreSQL. The note of a plan's
//! answer is encrypted.

use laravel::db;
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    PerformanceCheckin as CheckinRow, PerformanceCommitteeMember as CommitteeRow, PerformanceCycle as CycleRow,
    PerformanceCycleCompetency as CompetencyRow, PerformanceGoal as GoalRow, PerformanceMeasure as MeasureRow,
    PerformanceParticipant as ParticipantRow, PerformancePlanReview as ReviewRow,
};
use crate::domains::performance::domain::repositories::CycleRepository;
use crate::domains::performance::domain::{
    Cycle, CycleCompetency, CycleDetails, CycleStatus, Level, NewParticipant, Participant, PlanState, PlanStatus,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCycleRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

fn participants(rows: Vec<ParticipantRow>) -> Vec<Participant> {
    rows.into_iter().map(Participant::from).collect()
}

impl CycleRepository for PostgresCycleRepository {
    async fn lock(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let key = format!("performance_cycle:{}:{id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn add(
        &self,
        scope: TenantScope,
        details: &CycleDetails,
        created_by_sub: &str,
        client_key: Option<&str>,
    ) -> laravel::Result<Cycle> {
        let row = create!(CycleRow {
            tenant_id: scope.id(),
            name: details.name.clone(),
            starts_on: details.starts_on,
            ends_on: details.ends_on,
            join_until: details.join_until,
            scope_kind: details.scope.kind().to_owned(),
            scope_names: Json(details.scope.names().to_vec()),
            cadence: details.cadence,
            settings: Json(details.settings.clone()),
            status: CycleStatus::Draft,
            client_key: client_key.map(str::to_owned),
            created_by_sub: created_by_sub.to_owned(),
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Cycle>> {
        let row = CycleRow::query()
            .filter(CycleRow::tenant_id.eq(scope.id()) & CycleRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Cycle::from))
    }

    async fn list(&self, scope: TenantScope) -> laravel::Result<Vec<Cycle>> {
        let rows = CycleRow::query()
            .filter(CycleRow::tenant_id.eq(scope.id()))
            .order_by(CycleRow::starts_on.desc())
            .order_by(CycleRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Cycle::from).collect())
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<Cycle>> {
        let row = CycleRow::query()
            .filter(
                CycleRow::tenant_id.eq(scope.id())
                    & CycleRow::created_by_sub.eq(created_by_sub.to_owned())
                    & CycleRow::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(Cycle::from))
    }

    async fn update(&self, scope: TenantScope, id: u64, details: &CycleDetails) -> laravel::Result<()> {
        let held = CycleRow::tenant_id.eq(scope.id()) & CycleRow::id.eq(id);
        update!(CycleRow::query().filter(held) {
            name: details.name.clone(),
            starts_on: details.starts_on,
            ends_on: details.ends_on,
            join_until: details.join_until,
            scope_kind: details.scope.kind().to_owned(),
            scope_names: Json(details.scope.names().to_vec()),
            cadence: details.cadence,
            settings: Json(details.settings.clone()),
        })
        .await?;

        Ok(())
    }

    async fn transition(
        &self,
        scope: TenantScope,
        id: u64,
        from: CycleStatus,
        to: CycleStatus,
        on: Date,
    ) -> laravel::Result<bool> {
        let mut row = CycleRow::query()
            .filter(CycleRow::tenant_id.eq(scope.id()) & CycleRow::id.eq(id))
            .first_or_fail()
            .await?;
        if row.status != from {
            return Ok(false);
        }
        let opened_on = row.opened_on.or((to == CycleStatus::GoalSetting).then_some(on));
        let started_on = row.started_on.or((to == CycleStatus::InProgress).then_some(on));
        let review_opened_on = row.review_opened_on.or((to == CycleStatus::Review).then_some(on));
        update!(row {
            status: to,
            opened_on: opened_on,
            started_on: started_on,
            review_opened_on: review_opened_on,
        })
        .await?;

        Ok(true)
    }

    async fn remove(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let goals: Vec<u64> = GoalRow::query()
            .filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::cycle_id.eq(id))
            .get()
            .await?
            .into_iter()
            .map(|row| row.id)
            .collect();
        if !goals.is_empty() {
            MeasureRow::query()
                .filter(MeasureRow::tenant_id.eq(scope.id()) & MeasureRow::goal_id.is_in(goals))
                .delete()
                .await?;
        }
        CheckinRow::query()
            .filter(CheckinRow::tenant_id.eq(scope.id()) & CheckinRow::cycle_id.eq(id))
            .delete()
            .await?;
        ReviewRow::query()
            .filter(ReviewRow::tenant_id.eq(scope.id()) & ReviewRow::cycle_id.eq(id))
            .delete()
            .await?;
        GoalRow::query()
            .filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::cycle_id.eq(id))
            .delete()
            .await?;
        CompetencyRow::query()
            .filter(CompetencyRow::tenant_id.eq(scope.id()) & CompetencyRow::cycle_id.eq(id))
            .delete()
            .await?;
        ParticipantRow::query()
            .filter(ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::cycle_id.eq(id))
            .delete()
            .await?;
        CommitteeRow::query()
            .filter(CommitteeRow::tenant_id.eq(scope.id()) & CommitteeRow::cycle_id.eq(id))
            .delete()
            .await?;
        CycleRow::query()
            .filter(CycleRow::tenant_id.eq(scope.id()) & CycleRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn participants(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<Participant>> {
        let rows = ParticipantRow::query()
            .filter(ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::cycle_id.eq(cycle_id))
            .order_by(ParticipantRow::id.asc())
            .get()
            .await?;

        Ok(participants(rows))
    }

    async fn participant(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        employee_id: u64,
    ) -> laravel::Result<Option<Participant>> {
        let row = ParticipantRow::query()
            .filter(
                ParticipantRow::tenant_id.eq(scope.id())
                    & ParticipantRow::cycle_id.eq(cycle_id)
                    & ParticipantRow::employee_id.eq(employee_id),
            )
            .first()
            .await?;

        Ok(row.map(Participant::from))
    }

    async fn participations(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Participant>> {
        let rows = ParticipantRow::query()
            .filter(ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::employee_id.eq(employee_id))
            .get()
            .await?;

        Ok(participants(rows))
    }

    async fn cycles_managed_by(&self, scope: TenantScope, manager_employee_id: u64) -> laravel::Result<Vec<u64>> {
        let mut ids: Vec<u64> = ParticipantRow::query()
            .filter(
                ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::manager_employee_id.eq(manager_employee_id),
            )
            .get()
            .await?
            .into_iter()
            .map(|row| row.cycle_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();

        Ok(ids)
    }

    async fn add_participant(&self, scope: TenantScope, cycle_id: u64, new: NewParticipant) -> laravel::Result<()> {
        create!(ParticipantRow {
            tenant_id: scope.id(),
            cycle_id: cycle_id,
            employee_id: new.employee_id,
            manager_employee_id: new.manager_employee_id,
            department: new.department,
            position: new.position,
            branch: new.branch,
            plan_status: PlanStatus::Draft,
            plan_version: 0,
            asked_at_opening: false,
        })
        .await?;

        Ok(())
    }

    async fn remove_participant(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        ParticipantRow::query()
            .filter(ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn set_manager(
        &self,
        scope: TenantScope,
        participant_id: u64,
        manager_employee_id: Option<u64>,
    ) -> laravel::Result<()> {
        let held = ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::id.eq(participant_id);
        update!(ParticipantRow::query().filter(held) { manager_employee_id: manager_employee_id }).await?;

        Ok(())
    }

    async fn mark_asked_at_opening(&self, scope: TenantScope, participant_id: u64) -> laravel::Result<()> {
        let held = ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::id.eq(participant_id);
        update!(ParticipantRow::query().filter(held) { asked_at_opening: true }).await?;

        Ok(())
    }

    async fn set_plan(&self, scope: TenantScope, participant_id: u64, plan: &PlanState) -> laravel::Result<()> {
        let mut row = ParticipantRow::query()
            .filter(ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::id.eq(participant_id))
            .first_or_fail()
            .await?;
        update!(row {
            plan_status: plan.status,
            plan_version: whole(plan.version),
            plan_note: plan.note.clone(),
            submitted_on: plan.submitted_on,
            decided_on: plan.decided_on,
            decided_by_sub: plan.decided_by_sub.clone(),
        })
        .await?;

        Ok(())
    }

    async fn set_potential(
        &self,
        scope: TenantScope,
        participant_id: u64,
        potential: Option<Level>,
        by_sub: &str,
    ) -> laravel::Result<()> {
        let held = ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::id.eq(participant_id);
        update!(ParticipantRow::query().filter(held) {
            potential: potential,
            potential_by_sub: Some(by_sub.to_owned()),
        })
        .await?;

        Ok(())
    }

    async fn competencies(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<CycleCompetency>> {
        let rows = CompetencyRow::query()
            .filter(CompetencyRow::tenant_id.eq(scope.id()) & CompetencyRow::cycle_id.eq(cycle_id))
            .order_by(CompetencyRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(CycleCompetency::from).collect())
    }

    async fn replace_competencies(
        &self,
        scope: TenantScope,
        cycle_id: u64,
        chosen: &[CycleCompetency],
    ) -> laravel::Result<()> {
        CompetencyRow::query()
            .filter(CompetencyRow::tenant_id.eq(scope.id()) & CompetencyRow::cycle_id.eq(cycle_id))
            .delete()
            .await?;
        for one in chosen {
            create!(CompetencyRow {
                tenant_id: scope.id(),
                cycle_id: cycle_id,
                competency_id: one.competency_id,
                target: one.target,
                target_name: one.target_name.clone(),
                name: one.name.clone(),
                description: one.description.clone(),
                levels: Json(one.levels.clone()),
            })
            .await?;
        }

        Ok(())
    }
}
