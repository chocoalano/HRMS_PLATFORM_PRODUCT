//! Interviews, who interviews at them, and their scorecards in PostgreSQL. A scorecard's note is
//! encrypted.

use std::collections::HashMap;

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::mappers;
use super::records::{AtsInterview as Row, AtsInterviewer as PanelRow, AtsScorecard as CardRow};
use crate::domains::ats::domain::repositories::InterviewRepository;
use crate::domains::ats::domain::{Interview, Moved, NewInterview, NewScorecard, Scorecard};
use crate::shared::tenancy::TenantScope;

pub struct PostgresInterviewRepository;

/// The rows with the employees who interview at each, in the order given.
async fn with_panels(scope: TenantScope, rows: Vec<Row>) -> laravel::Result<Vec<Interview>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
    let members = PanelRow::query()
        .filter(PanelRow::tenant_id.eq(scope.id()) & PanelRow::interview_id.is_in(ids))
        .order_by(PanelRow::id.asc())
        .get()
        .await?;
    let mut panels: HashMap<u64, Vec<u64>> = HashMap::new();
    for member in members {
        panels.entry(member.interview_id).or_default().push(member.employee_id);
    }

    Ok(rows
        .into_iter()
        .map(|row| {
            let panel = panels.remove(&row.id).unwrap_or_default();
            mappers::interview(row, panel)
        })
        .collect())
}

async fn one(scope: TenantScope, row: Option<Row>) -> laravel::Result<Option<Interview>> {
    Ok(with_panels(scope, row.into_iter().collect()).await?.pop())
}

impl InterviewRepository for PostgresInterviewRepository {
    async fn add(&self, scope: TenantScope, new: NewInterview) -> laravel::Result<Interview> {
        let row = create!(Row {
            tenant_id: scope.id(),
            application_id: new.application_id,
            starts_at: new.starts_at,
            ends_at: new.ends_at,
            place: new.place,
            note: new.note,
            criteria: Json(new.criteria),
            client_key: new.client_key,
            created_by_sub: new.created_by_sub,
            revision: 0,
        })
        .await?;
        for &employee_id in &new.interviewers {
            create!(PanelRow {
                tenant_id: scope.id(),
                interview_id: row.id,
                employee_id: employee_id,
            })
            .await?;
        }

        Ok(mappers::interview(row, new.interviewers))
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Interview>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        one(scope, row).await
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<Interview>> {
        let row = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::created_by_sub.eq(created_by_sub.to_owned())
                    & Row::client_key.eq(Some(client_key.to_owned())),
            )
            .first()
            .await?;

        one(scope, row).await
    }

    async fn of_applications(&self, scope: TenantScope, application_ids: &[u64]) -> laravel::Result<Vec<Interview>> {
        if application_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::application_id.is_in(application_ids.to_vec()))
            .order_by(Row::starts_at.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        with_panels(scope, rows).await
    }

    async fn of_interviewer(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Interview>> {
        let theirs: Vec<u64> = PanelRow::query()
            .filter(PanelRow::tenant_id.eq(scope.id()) & PanelRow::employee_id.eq(employee_id))
            .get()
            .await?
            .into_iter()
            .map(|member| member.interview_id)
            .collect();
        if theirs.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.is_in(theirs) & Row::cancelled_at.is_null())
            .order_by(Row::starts_at.asc())
            .order_by(Row::id.asc())
            .get()
            .await?;

        with_panels(scope, rows).await
    }

    async fn call_off(&self, scope: TenantScope, id: u64, at: Timestamp) -> laravel::Result<()> {
        let held = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(held) { cancelled_at: Some(at) }).await?;

        Ok(())
    }

    async fn reschedule(&self, scope: TenantScope, id: u64, moved: &Moved) -> laravel::Result<()> {
        let mut row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first_or_fail()
            .await?;
        let revision = row.revision.saturating_add(1);
        update!(row {
            starts_at: moved.starts_at,
            ends_at: moved.ends_at,
            place: moved.place.clone(),
            note: moved.note.clone(),
            revision: revision,
        })
        .await?;
        let panel = PanelRow::tenant_id.eq(scope.id()) & PanelRow::interview_id.eq(id);
        update!(PanelRow::query().filter(panel) { reminded_on: None }).await?;

        Ok(())
    }

    async fn unreminded(&self, scope: TenantScope, before: Timestamp) -> laravel::Result<Vec<(Interview, Vec<u64>)>> {
        let waiting = PanelRow::query()
            .filter(PanelRow::tenant_id.eq(scope.id()) & PanelRow::reminded_on.is_null())
            .get()
            .await?;
        if waiting.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<u64> = waiting.iter().map(|one| one.interview_id).collect();
        let held =
            Row::tenant_id.eq(scope.id()) & Row::id.is_in(ids) & Row::cancelled_at.is_null() & Row::ends_at.lt(before);
        let rows = Row::query().filter(held).order_by(Row::id.asc()).get().await?;
        let mut unreminded: HashMap<u64, Vec<u64>> = HashMap::new();
        for one in waiting {
            unreminded.entry(one.interview_id).or_default().push(one.employee_id);
        }

        Ok(with_panels(scope, rows)
            .await?
            .into_iter()
            .map(|interview| {
                let theirs = unreminded.remove(&interview.id).unwrap_or_default();
                (interview, theirs)
            })
            .collect())
    }

    async fn reminded(&self, scope: TenantScope, interview_id: u64, employee_id: u64, on: Date) -> laravel::Result<()> {
        let one = PanelRow::tenant_id.eq(scope.id())
            & PanelRow::interview_id.eq(interview_id)
            & PanelRow::employee_id.eq(employee_id);
        update!(PanelRow::query().filter(one) { reminded_on: Some(on) }).await?;

        Ok(())
    }

    async fn scorecards(&self, scope: TenantScope, application_ids: &[u64]) -> laravel::Result<Vec<Scorecard>> {
        if application_ids.is_empty() {
            return Ok(Vec::new());
        }
        let theirs = CardRow::tenant_id.eq(scope.id()) & CardRow::application_id.is_in(application_ids.to_vec());
        let rows = CardRow::query()
            .filter(theirs)
            .order_by(CardRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Scorecard::from).collect())
    }

    async fn add_scorecard(&self, scope: TenantScope, new: NewScorecard) -> laravel::Result<()> {
        create!(CardRow {
            tenant_id: scope.id(),
            application_id: new.application_id,
            interview_id: new.interview_id,
            evaluator_employee_id: new.evaluator_employee_id,
            scores: Json(new.scores),
            total: i32::try_from(new.total).unwrap_or(0),
            note: (!new.note.is_empty()).then_some(new.note),
            submitted_at: new.submitted_at,
        })
        .await?;

        Ok(())
    }

    async fn move_to(&self, scope: TenantScope, from: u64, to: u64) -> laravel::Result<()> {
        let interviews = Row::tenant_id.eq(scope.id()) & Row::application_id.eq(from);
        update!(Row::query().filter(interviews) { application_id: to }).await?;
        let cards = CardRow::tenant_id.eq(scope.id()) & CardRow::application_id.eq(from);
        update!(CardRow::query().filter(cards) { application_id: to }).await?;

        Ok(())
    }
}
