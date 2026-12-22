//! The question bank, the quizzes of course versions and the attempts at them, in PostgreSQL.

use laravel::model::{create, update};

use super::records::{
    IDS_PER_QUERY, LmsQuestion as QuestionRow, LmsQuiz as QuizRow, LmsQuizAttempt as AttemptRow, LmsQuizItem as ItemRow,
};
use crate::domains::lms::domain::repositories::QuizRepository;
use crate::domains::lms::domain::{
    Attempt, AttemptStatus, Closing, NewAttempt, Question, QuestionContent, Quiz, QuizItem, QuizSettings,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresQuizRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

impl QuizRepository for PostgresQuizRepository {
    async fn questions(&self, scope: TenantScope) -> laravel::Result<Vec<Question>> {
        let rows = QuestionRow::query()
            .filter(QuestionRow::tenant_id.eq(scope.id()))
            .order_by(QuestionRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Question::from).collect())
    }

    async fn question(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Question>> {
        let row = QuestionRow::query()
            .filter(QuestionRow::tenant_id.eq(scope.id()) & QuestionRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Question::from))
    }

    async fn add_question(
        &self,
        scope: TenantScope,
        content: &QuestionContent,
        created_by_sub: &str,
        client_key: Option<&str>,
    ) -> laravel::Result<u64> {
        let row = create!(QuestionRow {
            tenant_id: scope.id(),
            kind: content.kind.as_str().to_owned(),
            topic: content.topic.clone(),
            question: content.text.clone(),
            options: serde_json::to_string(&content.options)?,
            correct: i32::from(content.correct),
            archived: false,
            client_key: client_key.map(str::to_owned),
            created_by_sub: created_by_sub.to_owned(),
        })
        .await?;

        Ok(row.id)
    }

    async fn question_by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<u64>> {
        let row = QuestionRow::query()
            .filter(
                QuestionRow::tenant_id.eq(scope.id())
                    & QuestionRow::created_by_sub.eq(created_by_sub.to_owned())
                    & QuestionRow::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(|row| row.id))
    }

    async fn update_question(&self, scope: TenantScope, id: u64, content: &QuestionContent) -> laravel::Result<()> {
        let held = QuestionRow::tenant_id.eq(scope.id()) & QuestionRow::id.eq(id);
        let options = serde_json::to_string(&content.options)?;
        update!(QuestionRow::query().filter(held) {
            kind: content.kind.as_str().to_owned(),
            topic: content.topic.clone(),
            question: content.text.clone(),
            options: options,
            correct: i32::from(content.correct),
        })
        .await?;

        Ok(())
    }

    async fn set_question_archived(&self, scope: TenantScope, id: u64, archived: bool) -> laravel::Result<()> {
        let held = QuestionRow::tenant_id.eq(scope.id()) & QuestionRow::id.eq(id);
        update!(QuestionRow::query().filter(held) { archived: archived }).await?;

        Ok(())
    }

    async fn quiz(&self, scope: TenantScope, version_id: u64) -> laravel::Result<Option<Quiz>> {
        let row = QuizRow::query()
            .filter(QuizRow::tenant_id.eq(scope.id()) & QuizRow::version_id.eq(version_id))
            .first()
            .await?;

        Ok(row.map(Quiz::from))
    }

    async fn quizzes(&self, scope: TenantScope, version_ids: &[u64]) -> laravel::Result<Vec<Quiz>> {
        if version_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = QuizRow::query()
            .filter(QuizRow::tenant_id.eq(scope.id()) & QuizRow::version_id.is_in(version_ids.to_vec()))
            .get()
            .await?;

        Ok(rows.into_iter().map(Quiz::from).collect())
    }

    async fn save_quiz(
        &self,
        scope: TenantScope,
        version_id: u64,
        settings: QuizSettings,
        question_ids: &[u64],
    ) -> laravel::Result<()> {
        let question_ids = serde_json::to_string(question_ids)?;
        let held = QuizRow::tenant_id.eq(scope.id()) & QuizRow::version_id.eq(version_id);
        let changed = update!(QuizRow::query().filter(held) {
            pass_score: whole(settings.pass_score),
            time_limit_minutes: settings.time_limit_minutes.map(whole),
            max_attempts: whole(settings.max_attempts),
            draw: settings.draw.map(whole),
            question_ids: question_ids.clone(),
        })
        .await?;
        if changed == 0 {
            create!(QuizRow {
                tenant_id: scope.id(),
                version_id: version_id,
                pass_score: whole(settings.pass_score),
                time_limit_minutes: settings.time_limit_minutes.map(whole),
                max_attempts: whole(settings.max_attempts),
                draw: settings.draw.map(whole),
                question_ids: question_ids,
            })
            .await?;
        }

        Ok(())
    }

    async fn remove_quiz(&self, scope: TenantScope, version_id: u64) -> laravel::Result<()> {
        ItemRow::query()
            .filter(ItemRow::tenant_id.eq(scope.id()) & ItemRow::version_id.eq(version_id))
            .delete()
            .await?;
        QuizRow::query()
            .filter(QuizRow::tenant_id.eq(scope.id()) & QuizRow::version_id.eq(version_id))
            .delete()
            .await?;

        Ok(())
    }

    async fn items(&self, scope: TenantScope, version_id: u64) -> laravel::Result<Vec<QuizItem>> {
        let rows = ItemRow::query()
            .filter(ItemRow::tenant_id.eq(scope.id()) & ItemRow::version_id.eq(version_id))
            .order_by(ItemRow::position.asc())
            .order_by(ItemRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(QuizItem::from).collect())
    }

    async fn add_item(
        &self,
        scope: TenantScope,
        version_id: u64,
        question_id: u64,
        content: &QuestionContent,
        position: u32,
    ) -> laravel::Result<()> {
        create!(ItemRow {
            tenant_id: scope.id(),
            version_id: version_id,
            question_id: question_id,
            kind: content.kind.as_str().to_owned(),
            question: content.text.clone(),
            options: serde_json::to_string(&content.options)?,
            correct: i32::from(content.correct),
            position: whole(position),
        })
        .await?;

        Ok(())
    }

    async fn attempts(&self, scope: TenantScope, enrollment_ids: &[u64]) -> laravel::Result<Vec<Attempt>> {
        let mut rows = Vec::new();
        for ids in enrollment_ids.chunks(IDS_PER_QUERY) {
            rows.extend(
                AttemptRow::query()
                    .filter(AttemptRow::tenant_id.eq(scope.id()) & AttemptRow::enrollment_id.is_in(ids.to_vec()))
                    .get()
                    .await?,
            );
        }
        rows.sort_by_key(|row| (row.number, row.id));

        Ok(rows.into_iter().map(Attempt::from).collect())
    }

    async fn attempt(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Attempt>> {
        let row = AttemptRow::query()
            .filter(AttemptRow::tenant_id.eq(scope.id()) & AttemptRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Attempt::from))
    }

    async fn open_attempts(&self, scope: TenantScope) -> laravel::Result<Vec<Attempt>> {
        let rows = AttemptRow::query()
            .filter(
                AttemptRow::tenant_id.eq(scope.id()) & AttemptRow::status.eq(AttemptStatus::Open.as_str().to_owned()),
            )
            .order_by(AttemptRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Attempt::from).collect())
    }

    async fn add_attempt(&self, scope: TenantScope, new: NewAttempt) -> laravel::Result<u64> {
        let presented: Vec<(u64, &[u8])> = new
            .presented
            .iter()
            .map(|one| (one.item, one.order.as_slice()))
            .collect();
        let row = create!(AttemptRow {
            tenant_id: scope.id(),
            enrollment_id: new.enrollment_id,
            employee_id: new.employee_id,
            version_id: new.version_id,
            number: whole(new.number),
            status: AttemptStatus::Open.as_str().to_owned(),
            started_at: new.started_at,
            deadline_at: new.deadline_at,
            submitted_at: None,
            presented: serde_json::to_string(&presented)?,
            answers: None,
            correct_count: 0,
            question_count: whole(u32::try_from(new.presented.len()).unwrap_or(u32::MAX)),
            passed: false,
        })
        .await?;

        Ok(row.id)
    }

    async fn close_attempt(&self, scope: TenantScope, id: u64, closing: &Closing) -> laravel::Result<bool> {
        let held = AttemptRow::tenant_id.eq(scope.id())
            & AttemptRow::id.eq(id)
            & AttemptRow::status.eq(AttemptStatus::Open.as_str().to_owned());
        let answers = serde_json::to_string(&closing.answers)?;
        let changed = update!(AttemptRow::query().filter(held) {
            status: closing.status.as_str().to_owned(),
            submitted_at: Some(closing.at),
            answers: Some(answers),
            correct_count: whole(closing.correct),
            passed: closing.passed,
        })
        .await?;

        Ok(changed > 0)
    }
}
