//! Requests and their turns in PostgreSQL.

use std::collections::HashMap;

use laravel::db::{self, Condition};
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::mappers;
use super::records::{ApprovalRequest, ApprovalRule, ApprovalStep};
use crate::domains::approvals::domain::repositories::ApprovalRepository;
use crate::domains::approvals::domain::{
    Extra, NewRequest, OnOverdue, Request, Rule, State, Step, Subject, Terms, Turn,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresApprovalRepository;

impl ApprovalRepository for PostgresApprovalRepository {
    async fn rules(&self, scope: TenantScope) -> laravel::Result<Vec<(Subject, Rule)>> {
        let rows = ApprovalRule::query()
            .filter(ApprovalRule::tenant_id.eq(scope.id()))
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| {
                let rule = Rule {
                    levels: u8::try_from(row.levels).unwrap_or(1),
                    extra: Extra {
                        department_head: row.department_head,
                        hr: row.hr,
                        finance: row.finance,
                    },
                    terms: Terms {
                        version: u32::try_from(row.version).unwrap_or_default(),
                        hours: row.hours.and_then(|hours| u16::try_from(hours).ok()),
                        on_overdue: row.on_overdue,
                    },
                };

                (row.subject, rule)
            })
            .collect())
    }

    async fn save_rule(
        &self,
        scope: TenantScope,
        subject: Subject,
        levels: u8,
        extra: Extra,
        hours: Option<u16>,
        on_overdue: OnOverdue,
    ) -> laravel::Result<u32> {
        let one = ApprovalRule::tenant_id.eq(scope.id()) & ApprovalRule::subject.eq(subject);
        let held = ApprovalRule::query().filter(one.clone()).get().await?;
        let version = held.first().map_or(1, |row| row.version + 1);
        if held.is_empty() {
            create!(ApprovalRule {
                tenant_id: scope.id(),
                subject: subject,
                levels: i32::from(levels),
                department_head: extra.department_head,
                hr: extra.hr,
                finance: extra.finance,
                hours: hours.map(i32::from),
                on_overdue: on_overdue,
                version: version,
            })
            .await?;
        } else {
            update!(ApprovalRule::query().filter(one) {
                levels: i32::from(levels),
                department_head: extra.department_head,
                hr: extra.hr,
                finance: extra.finance,
                hours: hours.map(i32::from),
                on_overdue: on_overdue,
                version: version,
            })
            .await?;
        }

        Ok(u32::try_from(version).unwrap_or_default())
    }

    async fn add(
        &self,
        scope: TenantScope,
        request: &NewRequest,
        turns: &[Turn],
        terms: Terms,
        first_due: Option<Timestamp>,
    ) -> laravel::Result<Request> {
        let request = request.clone();
        let row = create!(ApprovalRequest {
            tenant_id: scope.id(),
            subject: request.subject,
            subject_id: request.subject_id,
            employee_id: request.employee_id,
            requested_by_sub: request.requested_by_sub,
            title: request.title.chars().take(200).collect::<String>(),
            detail: request.detail.chars().take(1000).collect::<String>(),
            evidence_url: request.evidence_url,
            checks: Some(db::Json(request.checks)),
            adjustable_amount: request.adjustable,
            state: State::Pending,
            rule_version: i32::try_from(terms.version).unwrap_or_default(),
            hours: terms.hours.map(i32::from),
            on_overdue: terms.on_overdue,
        })
        .await?;
        let mut steps = Vec::new();
        for (level, turn) in (1..).zip(turns) {
            let step = create!(ApprovalStep {
                tenant_id: scope.id(),
                request_id: row.id,
                level: level,
                approver_id: turn.approver_id,
                standing_in_for: turn.standing_in_for,
                pool: turn.pool,
                due_at: first_due.filter(|_| level == 1),
            })
            .await?;
            steps.push(Step::from(step));
        }

        Ok(mappers::request(row, steps))
    }

    async fn start_turn(
        &self,
        scope: TenantScope,
        request_id: u64,
        level: u8,
        due_at: Option<Timestamp>,
    ) -> laravel::Result<()> {
        update!(ApprovalStep::query().filter(turn(scope, request_id, level)) {
            due_at: due_at,
        })
        .await?;

        Ok(())
    }

    async fn mark_reminded(&self, scope: TenantScope, request_id: u64, level: u8) -> laravel::Result<()> {
        update!(ApprovalStep::query().filter(turn(scope, request_id, level)) {
            reminded_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn mark_overdue(&self, scope: TenantScope, request_id: u64, level: u8) -> laravel::Result<()> {
        update!(ApprovalStep::query().filter(turn(scope, request_id, level)) {
            overdue_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Request>> {
        let rows = ApprovalRequest::query()
            .filter(ApprovalRequest::tenant_id.eq(scope.id()) & ApprovalRequest::id.eq(id))
            .get()
            .await?;

        Ok(with_steps(scope, rows).await?.into_iter().next())
    }

    async fn of(&self, scope: TenantScope, subject: Subject, subject_ids: &[u64]) -> laravel::Result<Vec<Request>> {
        if subject_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = ApprovalRequest::query()
            .filter(
                ApprovalRequest::tenant_id.eq(scope.id())
                    & ApprovalRequest::subject.eq(subject)
                    & ApprovalRequest::subject_id.is_in(subject_ids.to_vec()),
            )
            .order_by(ApprovalRequest::id.asc())
            .get()
            .await?;

        with_steps(scope, rows).await
    }

    async fn since(&self, scope: TenantScope, from: Timestamp) -> laravel::Result<Vec<Request>> {
        let rows = ApprovalRequest::query()
            .filter(ApprovalRequest::tenant_id.eq(scope.id()) & ApprovalRequest::created_at.ge(from))
            .order_by(ApprovalRequest::id.asc())
            .get()
            .await?;

        with_steps(scope, rows).await
    }

    async fn pending(&self, scope: TenantScope) -> laravel::Result<Vec<Request>> {
        let rows = ApprovalRequest::query()
            .filter(ApprovalRequest::tenant_id.eq(scope.id()) & ApprovalRequest::state.eq(State::Pending))
            .order_by(ApprovalRequest::id.asc())
            .get()
            .await?;

        with_steps(scope, rows).await
    }

    async fn answer(
        &self,
        scope: TenantScope,
        request_id: u64,
        level: u8,
        approved: bool,
        by_sub: &str,
        note: Option<&str>,
    ) -> laravel::Result<bool> {
        let open = turn(scope, request_id, level) & ApprovalStep::approved.is_null();
        let written = update!(ApprovalStep::query().filter(open) {
            approved: Some(approved),
            decided_by_sub: Some(by_sub.to_owned()),
            decided_at: Some(laravel::now().timestamp()),
            note: note.map(str::to_owned),
        })
        .await?;

        Ok(written > 0)
    }

    async fn settle(&self, scope: TenantScope, request_id: u64, state: State) -> laravel::Result<bool> {
        let waiting = ApprovalRequest::tenant_id.eq(scope.id())
            & ApprovalRequest::id.eq(request_id)
            & ApprovalRequest::state.eq(State::Pending);
        let written = update!(ApprovalRequest::query().filter(waiting) {
            state: state,
        })
        .await?;

        Ok(written > 0)
    }

    async fn redact(
        &self,
        scope: TenantScope,
        subject: Subject,
        subject_ids: &[u64],
        title: &str,
    ) -> laravel::Result<Vec<u64>> {
        if subject_ids.is_empty() {
            return Ok(Vec::new());
        }
        let theirs = ApprovalRequest::tenant_id.eq(scope.id())
            & ApprovalRequest::subject.eq(subject)
            & ApprovalRequest::subject_id.is_in(subject_ids.to_vec());
        let ids: Vec<u64> = ApprovalRequest::query()
            .filter(theirs)
            .get()
            .await?
            .into_iter()
            .map(|row| row.id)
            .collect();
        if ids.is_empty() {
            return Ok(ids);
        }
        let requests = ApprovalRequest::tenant_id.eq(scope.id()) & ApprovalRequest::id.is_in(ids.clone());
        update!(ApprovalRequest::query().filter(requests) {
            title: title.to_owned(),
            detail: String::new(),
            evidence_url: None,
            checks: None,
        })
        .await?;
        let steps = ApprovalStep::tenant_id.eq(scope.id()) & ApprovalStep::request_id.is_in(ids.clone());
        update!(ApprovalStep::query().filter(steps) { note: None }).await?;

        Ok(ids)
    }
}

fn turn(scope: TenantScope, request_id: u64, level: u8) -> Condition {
    ApprovalStep::tenant_id.eq(scope.id())
        & ApprovalStep::request_id.eq(request_id)
        & ApprovalStep::level.eq(i32::from(level))
}

async fn with_steps(scope: TenantScope, rows: Vec<ApprovalRequest>) -> laravel::Result<Vec<Request>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
    let steps = ApprovalStep::query()
        .filter(ApprovalStep::tenant_id.eq(scope.id()) & ApprovalStep::request_id.is_in(ids))
        .order_by(ApprovalStep::level.asc())
        .get()
        .await?;
    let mut by_request: HashMap<u64, Vec<Step>> = HashMap::new();
    for step in steps {
        by_request.entry(step.request_id).or_default().push(step.into());
    }

    Ok(rows
        .into_iter()
        .map(|row| {
            let steps = by_request.remove(&row.id).unwrap_or_default();

            mappers::request(row, steps)
        })
        .collect())
}
