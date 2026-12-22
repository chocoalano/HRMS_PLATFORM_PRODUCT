//! The quiz of a course's draft. Publishing the draft copies the chosen questions into the
//! version, which then keeps them whatever happens to the bank.

use std::collections::HashSet;

use laravel::db;
use serde_json::json;

use super::manage_courses::{draft_of, note};
use crate::domains::lms::application::ports::Ports;
use crate::domains::lms::domain::repositories::{CourseRepository, QuizRepository};
use crate::domains::lms::domain::{AuditAction, Question, QuizRefusal, QuizSettings, policies};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, QuizRefusal>>;

/// The bank questions by these ids, in that order, when every one may be chosen.
pub(super) async fn chosen(
    ports: &impl Ports,
    scope: TenantScope,
    question_ids: &[u64],
) -> laravel::Result<Option<Vec<Question>>> {
    let mut bank = ports.quizzes().questions(scope).await?;
    let mut chosen = Vec::with_capacity(question_ids.len());
    for id in question_ids {
        let Some(at) = bank.iter().position(|one| one.id == *id && !one.archived) else {
            return Ok(None);
        };
        chosen.push(bank.swap_remove(at));
    }

    Ok(Some(chosen))
}

/// Writes the draft's quiz.
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    course_id: u64,
    settings: QuizSettings,
    mut question_ids: Vec<u64>,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let mut seen = HashSet::new();
    question_ids.retain(|id| seen.insert(*id));
    if let Err(refusal) = policies::quiz(settings, question_ids.len()) {
        return Ok(Err(refusal));
    }

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        if ports.courses().find(scope, course_id).await?.is_none() {
            return Ok(Err(QuizRefusal::Unknown));
        }
        let Some(draft) = draft_of(ports, scope, course_id).await? else {
            return Ok(Err(QuizRefusal::Frozen));
        };
        if chosen(ports, scope, &question_ids).await?.is_none() {
            return Ok(Err(QuizRefusal::UnknownQuestion));
        }
        let held = ports.quizzes().quiz(scope, draft.id).await?;
        if held.is_some_and(|held| held.settings == settings && held.question_ids == question_ids) {
            return Ok(Ok(()));
        }
        ports
            .quizzes()
            .save_quiz(scope, draft.id, settings, &question_ids)
            .await?;
        let meta = json!({
            "version_id": draft.id,
            "questions": question_ids.len(),
            "pass_score": settings.pass_score,
            "max_attempts": settings.max_attempts,
        });
        note(ports, tenant, Some(user), AuditAction::QuizSaved, course_id, meta).await?;

        Ok(Ok(()))
    })
    .await
}

/// Takes the quiz off the draft: the course is then completed by its lessons alone.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        if ports.courses().find(scope, course_id).await?.is_none() {
            return Ok(Err(QuizRefusal::Unknown));
        }
        let Some(draft) = draft_of(ports, scope, course_id).await? else {
            return Ok(Err(QuizRefusal::Frozen));
        };
        if ports.quizzes().quiz(scope, draft.id).await?.is_none() {
            return Ok(Ok(()));
        }
        ports.quizzes().remove_quiz(scope, draft.id).await?;
        let meta = json!({ "version_id": draft.id });
        note(ports, tenant, Some(user), AuditAction::QuizRemoved, course_id, meta).await?;

        Ok(Ok(()))
    })
    .await
}
