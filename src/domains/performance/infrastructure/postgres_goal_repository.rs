//! Goals, their measures and the history of a person's set, in PostgreSQL. A history note is
//! encrypted.

use std::collections::HashMap;

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::mappers;
use super::records::{
    PerformanceGoal as GoalRow, PerformanceMeasure as MeasureRow, PerformancePlanReview as ReviewRow,
};
use crate::domains::performance::domain::repositories::GoalRepository;
use crate::domains::performance::domain::{
    Decimal, Goal, GoalDetails, GoalLevel, Measure, MeasureDetails, NewGoal, NewPlanReview, PlanReview,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresGoalRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

/// The goals with their measures.
async fn with_measures(scope: TenantScope, rows: Vec<GoalRow>) -> laravel::Result<Vec<Goal>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
    let mut measures: HashMap<u64, Vec<Measure>> = HashMap::new();
    for row in MeasureRow::query()
        .filter(MeasureRow::tenant_id.eq(scope.id()) & MeasureRow::goal_id.is_in(ids))
        .order_by(MeasureRow::position.asc())
        .order_by(MeasureRow::id.asc())
        .get()
        .await?
    {
        measures.entry(row.goal_id).or_default().push(Measure::from(row));
    }

    Ok(rows
        .into_iter()
        .map(|row| {
            let of = measures.remove(&row.id).unwrap_or_default();
            mappers::goal(row, of)
        })
        .collect())
}

async fn add_measure(scope: TenantScope, goal_id: u64, place: u32, asked: &MeasureDetails) -> laravel::Result<()> {
    create!(MeasureRow {
        tenant_id: scope.id(),
        goal_id: goal_id,
        position: whole(place),
        title: asked.title.clone(),
        direction: asked.direction,
        target: asked.target.raw(),
        unit: asked.unit.clone(),
    })
    .await?;

    Ok(())
}

impl GoalRepository for PostgresGoalRepository {
    async fn of_cycle(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<Goal>> {
        let rows = GoalRow::query()
            .filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::cycle_id.eq(cycle_id))
            .order_by(GoalRow::id.asc())
            .get()
            .await?;

        with_measures(scope, rows).await
    }

    async fn shared(&self, scope: TenantScope, cycle_id: u64) -> laravel::Result<Vec<Goal>> {
        let rows = GoalRow::query()
            .filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::cycle_id.eq(cycle_id) & GoalRow::employee_id.is_null())
            .order_by(GoalRow::id.asc())
            .get()
            .await?;
        let mut goals = with_measures(scope, rows).await?;
        goals.sort_by_key(|goal| (goal.level != GoalLevel::Company, goal.id));

        Ok(goals)
    }

    async fn of_employee(&self, scope: TenantScope, cycle_id: u64, employee_id: u64) -> laravel::Result<Vec<Goal>> {
        let rows = GoalRow::query()
            .filter(
                GoalRow::tenant_id.eq(scope.id())
                    & GoalRow::cycle_id.eq(cycle_id)
                    & GoalRow::employee_id.eq(employee_id),
            )
            .order_by(GoalRow::id.asc())
            .get()
            .await?;

        with_measures(scope, rows).await
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Goal>> {
        let rows = GoalRow::query()
            .filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::id.eq(id))
            .get()
            .await?;

        Ok(with_measures(scope, rows).await?.pop())
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<u64>> {
        let row = GoalRow::query()
            .filter(
                GoalRow::tenant_id.eq(scope.id())
                    & GoalRow::created_by_sub.eq(created_by_sub.to_owned())
                    & GoalRow::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(|row| row.id))
    }

    async fn add(&self, scope: TenantScope, new: NewGoal) -> laravel::Result<u64> {
        let details = new.details;
        let row = create!(GoalRow {
            tenant_id: scope.id(),
            cycle_id: new.cycle_id,
            level: new.level,
            department: new.department,
            employee_id: new.employee_id,
            parent_id: details.parent_id,
            kind: details.kind,
            title: details.title,
            description: details.description,
            weight: whole(details.weight),
            client_key: new.client_key,
            created_by_sub: new.created_by_sub,
        })
        .await?;
        for (place, measure) in (1u32..).zip(&details.measures) {
            add_measure(scope, row.id, place, measure).await?;
        }

        Ok(row.id)
    }

    async fn update(&self, scope: TenantScope, id: u64, details: &GoalDetails) -> laravel::Result<()> {
        let mut row = GoalRow::query()
            .filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::id.eq(id))
            .first_or_fail()
            .await?;
        update!(row {
            parent_id: details.parent_id,
            kind: details.kind,
            title: details.title.clone(),
            description: details.description.clone(),
            weight: whole(details.weight),
        })
        .await?;

        let kept: Vec<u64> = details.measures.iter().filter_map(|one| one.id).collect();
        let existing = MeasureRow::query()
            .filter(MeasureRow::tenant_id.eq(scope.id()) & MeasureRow::goal_id.eq(id))
            .get()
            .await?;
        let gone: Vec<u64> = existing
            .iter()
            .map(|one| one.id)
            .filter(|one| !kept.contains(one))
            .collect();
        if !gone.is_empty() {
            MeasureRow::query()
                .filter(MeasureRow::tenant_id.eq(scope.id()) & MeasureRow::id.is_in(gone))
                .delete()
                .await?;
        }
        for (place, asked) in (1u32..).zip(&details.measures) {
            match asked.id {
                Some(measure) => {
                    let held =
                        MeasureRow::tenant_id.eq(scope.id()) & MeasureRow::goal_id.eq(id) & MeasureRow::id.eq(measure);
                    update!(MeasureRow::query().filter(held.clone()) {
                        position: whole(place),
                        title: asked.title.clone(),
                        direction: asked.direction,
                        target: asked.target.raw(),
                        unit: asked.unit.clone(),
                    })
                    .await?;
                    // A number recorded for one direction would be scored as something else under another.
                    if existing
                        .iter()
                        .any(|one| one.id == measure && one.direction != asked.direction)
                    {
                        update!(MeasureRow::query().filter(held) {
                            actual: None::<i64>,
                            actual_on: None::<Date>,
                        })
                        .await?;
                    }
                }
                None => add_measure(scope, id, place, asked).await?,
            }
        }

        Ok(())
    }

    async fn remove(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let children = GoalRow::tenant_id.eq(scope.id()) & GoalRow::parent_id.eq(id);
        update!(GoalRow::query().filter(children) { parent_id: None }).await?;
        MeasureRow::query()
            .filter(MeasureRow::tenant_id.eq(scope.id()) & MeasureRow::goal_id.eq(id))
            .delete()
            .await?;
        GoalRow::query()
            .filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn record(&self, scope: TenantScope, measure_id: u64, actual: Decimal, on: Date) -> laravel::Result<()> {
        let held = MeasureRow::tenant_id.eq(scope.id()) & MeasureRow::id.eq(measure_id);
        update!(MeasureRow::query().filter(held) {
            actual: Some(actual.raw()),
            actual_on: Some(on),
        })
        .await?;

        Ok(())
    }

    async fn add_review(&self, scope: TenantScope, review: NewPlanReview) -> laravel::Result<()> {
        create!(ReviewRow {
            tenant_id: scope.id(),
            cycle_id: review.cycle_id,
            employee_id: review.employee_id,
            action: review.action,
            version: whole(review.version),
            note: review.note,
            actor_sub: review.actor_sub,
            actor_employee_id: review.actor_employee_id,
            snapshot: Json(review.snapshot),
        })
        .await?;

        Ok(())
    }

    async fn reviews(&self, scope: TenantScope, cycle_id: u64, employee_id: u64) -> laravel::Result<Vec<PlanReview>> {
        let rows = ReviewRow::query()
            .filter(
                ReviewRow::tenant_id.eq(scope.id())
                    & ReviewRow::cycle_id.eq(cycle_id)
                    & ReviewRow::employee_id.eq(employee_id),
            )
            .order_by(ReviewRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(PlanReview::from).collect())
    }
}
