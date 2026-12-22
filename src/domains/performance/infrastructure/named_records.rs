//! The department and position names a cycle keeps. A cycle still running follows a rename; a
//! published or closed one keeps the names it ran under.

use laravel::db;
use laravel::db::Json;
use laravel::model::update;

use super::records::{
    PerformanceCommitteeMember as CommitteeRow, PerformanceCycle as CycleRow,
    PerformanceCycleCompetency as CompetencyRow, PerformanceGoal as GoalRow, PerformanceParticipant as ParticipantRow,
    PerformanceResult as ResultRow,
};
use crate::domains::organization::{Answering, Field, NamedRecords, same_name};
use crate::domains::performance::domain::{CompetencyTarget, CycleStatus};
use crate::shared::tenancy::TenantScope;

pub struct CycleNames;

impl NamedRecords for CycleNames {
    fn rename<'a>(&'a self, scope: TenantScope, field: Field, from: &'a str, to: &'a str) -> Answering<'a, ()> {
        Box::pin(async move {
            let running: Vec<CycleRow> = CycleRow::query()
                .filter(CycleRow::tenant_id.eq(scope.id()))
                .get()
                .await?
                .into_iter()
                .filter(|cycle| !matches!(cycle.status, CycleStatus::Published | CycleStatus::Closed))
                .collect();
            if running.is_empty() {
                return Ok(());
            }
            let cycles: Vec<u64> = running.iter().map(|cycle| cycle.id).collect();
            let name = from.to_lowercase();

            let target = match field {
                Field::Department => CompetencyTarget::Department,
                Field::Position => CompetencyTarget::Position,
            };
            let competencies = CompetencyRow::query()
                .filter(CompetencyRow::tenant_id.eq(scope.id()) & CompetencyRow::cycle_id.is_in(cycles.clone()))
                .get()
                .await?;
            for competency in competencies {
                if competency.target != target || !same_name(&competency.target_name, from) {
                    continue;
                }
                let held = CompetencyRow::tenant_id.eq(scope.id()) & CompetencyRow::id.eq(competency.id);
                update!(CompetencyRow::query().filter(held) {
                    target_name: to.to_owned(),
                })
                .await?;
            }

            let participants = ParticipantRow::query()
                .filter(ParticipantRow::tenant_id.eq(scope.id()) & ParticipantRow::cycle_id.is_in(cycles.clone()));
            if field == Field::Position {
                update!(participants.filter(db::raw!("lower(position) = {name}")) {
                    position: Some(to.to_owned()),
                })
                .await?;

                return Ok(());
            }
            update!(participants.filter(db::raw!("lower(department) = {name}")) {
                department: Some(to.to_owned()),
            })
            .await?;
            let goals =
                GoalRow::query().filter(GoalRow::tenant_id.eq(scope.id()) & GoalRow::cycle_id.is_in(cycles.clone()));
            update!(goals.filter(db::raw!("lower(department) = {name}")) {
                department: Some(to.to_owned()),
            })
            .await?;
            let results = ResultRow::query()
                .filter(ResultRow::tenant_id.eq(scope.id()) & ResultRow::cycle_id.is_in(cycles.clone()));
            update!(results.filter(db::raw!("lower(department) = {name}")) {
                department: Some(to.to_owned()),
            })
            .await?;

            for cycle in running.iter().filter(|cycle| cycle.scope_kind == "departments") {
                if let Some(names) = renamed(&cycle.scope_names.0, from, to) {
                    let held = CycleRow::tenant_id.eq(scope.id()) & CycleRow::id.eq(cycle.id);
                    update!(CycleRow::query().filter(held) {
                        scope_names: Json(names),
                    })
                    .await?;
                }
            }
            let members = CommitteeRow::query()
                .filter(CommitteeRow::tenant_id.eq(scope.id()) & CommitteeRow::cycle_id.is_in(cycles))
                .get()
                .await?;
            for member in members {
                if let Some(names) = renamed(&member.departments.0, from, to) {
                    let held = CommitteeRow::tenant_id.eq(scope.id()) & CommitteeRow::id.eq(member.id);
                    update!(CommitteeRow::query().filter(held) {
                        departments: Json(names),
                    })
                    .await?;
                }
            }

            Ok(())
        })
    }
}

/// The list with `from` called `to`, once. `None` when it did not name `from`.
fn renamed(names: &[String], from: &str, to: &str) -> Option<Vec<String>> {
    if !names.iter().any(|name| same_name(name, from)) {
        return None;
    }
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        let name = if same_name(name, from) { to } else { name };
        if !kept.iter().any(|one| same_name(one, name)) {
            kept.push(name.to_owned());
        }
    }

    Some(kept)
}
