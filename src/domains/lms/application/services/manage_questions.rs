//! The question bank. What is changed here reaches a quiz only in the versions published
//! afterwards: a published version has its own copy.

use laravel::db;
use serde_json::json;

use crate::domains::lms::application::ports::{Journal, Ports};
use crate::domains::lms::domain::repositories::QuizRepository;
use crate::domains::lms::domain::{AuditAction, AuditEntry, Question, QuestionContent, QuestionRefusal, policies};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, QuestionRefusal>>;

/// What is kept about a change to a question: which, never what it says or answers.
async fn note(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    action: AuditAction,
    question_id: u64,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: format!("lms_question:{question_id}"),
        meta: json!({ "question_id": question_id }),
    };

    ports.journal().audit(tenant, Some(user), entry).await
}

pub async fn list(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Question>> {
    ports.quizzes().questions(scope).await
}

/// A new question. The same form sent twice makes one.
pub async fn create(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    typed: QuestionContent,
    client_key: Option<String>,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let content = match policies::question(typed) {
        Ok(content) => content,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let key = client_key.as_deref();
    let made = db::transaction(async |_| {
        if let Some(key) = key
            && let Some(made) = ports.quizzes().question_by_client_key(scope, &user.sub, key).await?
        {
            return Ok(made);
        }
        let id = ports.quizzes().add_question(scope, &content, &user.sub, key).await?;
        note(ports, tenant, user, AuditAction::QuestionCreated, id).await?;

        Ok::<_, laravel::Error>(id)
    })
    .await;

    match made {
        // The same form at the same moment.
        Err(error) if db::is_unique_violation(&error) => {
            let made = match key {
                Some(key) => ports.quizzes().question_by_client_key(scope, &user.sub, key).await?,
                None => None,
            };
            made.map_or(Err(error), |id| Ok(Ok(id)))
        }
        made => made.map(Ok),
    }
}

pub async fn update(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, typed: QuestionContent) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let content = match policies::question(typed) {
        Ok(content) => content,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        let Some(question) = ports.quizzes().question(scope, id).await? else {
            return Ok(Err(QuestionRefusal::Unknown));
        };
        if question.content == content {
            return Ok(Ok(()));
        }
        ports.quizzes().update_question(scope, id, &content).await?;
        note(ports, tenant, user, AuditAction::QuestionUpdated, id).await?;

        Ok(Ok(()))
    })
    .await
}

/// An archived question is not chosen for a quiz any more; quizzes that have a copy keep it.
pub async fn set_archived(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, archived: bool) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let Some(question) = ports.quizzes().question(scope, id).await? else {
            return Ok(Err(QuestionRefusal::Unknown));
        };
        if question.archived == archived {
            return Ok(Ok(()));
        }
        ports.quizzes().set_question_archived(scope, id, archived).await?;
        let action = if archived {
            AuditAction::QuestionArchived
        } else {
            AuditAction::QuestionRestored
        };
        note(ports, tenant, user, action, id).await?;

        Ok(Ok(()))
    })
    .await
}
