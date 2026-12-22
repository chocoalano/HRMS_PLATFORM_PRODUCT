//! Courses, their versions, chapters and lessons, in PostgreSQL.

use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    LmsAssignmentRule as RuleRow, LmsChapter as ChapterRow, LmsCourse as CourseRow, LmsCourseVersion as VersionRow,
    LmsLesson as LessonRow, LmsQuiz as QuizRow,
};
use crate::domains::lms::domain::repositories::CourseRepository;
use crate::domains::lms::domain::{
    Chapter, Course, CourseSettings, CourseVersion, Lesson, LessonContent, LessonKind, VersionStatus,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresCourseRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

fn size(content: &LessonContent) -> Option<i64> {
    content
        .file
        .as_ref()
        .map(|file| i64::try_from(file.size).unwrap_or(i64::MAX))
}

impl CourseRepository for PostgresCourseRepository {
    async fn lock(&self, scope: TenantScope, course_id: u64) -> laravel::Result<()> {
        let key = format!("lms_course:{}:{course_id}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn add(
        &self,
        scope: TenantScope,
        settings: CourseSettings,
        created_by_sub: &str,
        client_key: Option<&str>,
    ) -> laravel::Result<Course> {
        let row = create!(CourseRow {
            tenant_id: scope.id(),
            mandatory: settings.mandatory,
            due_days: settings.due_days.map(whole),
            archived: false,
            published_version_id: None,
            client_key: client_key.map(str::to_owned),
            created_by_sub: created_by_sub.to_owned(),
            certificate: settings.certificate,
            validity_months: settings.validity_months.map(whole),
            renew_days: whole(settings.renew_days),
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Course>> {
        let row = CourseRow::query()
            .filter(CourseRow::tenant_id.eq(scope.id()) & CourseRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Course::from))
    }

    async fn list(&self, scope: TenantScope) -> laravel::Result<Vec<Course>> {
        let rows = CourseRow::query()
            .filter(CourseRow::tenant_id.eq(scope.id()))
            .order_by(CourseRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Course::from).collect())
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<u64>> {
        let row = CourseRow::query()
            .filter(
                CourseRow::tenant_id.eq(scope.id())
                    & CourseRow::created_by_sub.eq(created_by_sub.to_owned())
                    & CourseRow::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(|row| row.id))
    }

    async fn set_settings(&self, scope: TenantScope, id: u64, settings: CourseSettings) -> laravel::Result<()> {
        let held = CourseRow::tenant_id.eq(scope.id()) & CourseRow::id.eq(id);
        update!(CourseRow::query().filter(held) {
            mandatory: settings.mandatory,
            due_days: settings.due_days.map(whole),
            certificate: settings.certificate,
            validity_months: settings.validity_months.map(whole),
            renew_days: whole(settings.renew_days),
        })
        .await?;

        Ok(())
    }

    async fn set_archived(&self, scope: TenantScope, id: u64, archived: bool) -> laravel::Result<()> {
        let held = CourseRow::tenant_id.eq(scope.id()) & CourseRow::id.eq(id);
        update!(CourseRow::query().filter(held) { archived: archived }).await?;

        Ok(())
    }

    async fn remove(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        for version in self.versions(scope, id).await? {
            self.remove_version(scope, version.id).await?;
        }
        RuleRow::query()
            .filter(RuleRow::tenant_id.eq(scope.id()) & RuleRow::course_id.eq(id))
            .delete()
            .await?;
        CourseRow::query()
            .filter(CourseRow::tenant_id.eq(scope.id()) & CourseRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn add_version(
        &self,
        scope: TenantScope,
        course_id: u64,
        number: u32,
        title: &str,
        description: &str,
    ) -> laravel::Result<CourseVersion> {
        let row = create!(VersionRow {
            tenant_id: scope.id(),
            course_id: course_id,
            number: whole(number),
            status: VersionStatus::Draft.as_str().to_owned(),
            title: title.to_owned(),
            description: description.to_owned(),
            published_on: None,
            published_by_sub: None,
        })
        .await?;

        Ok(row.into())
    }

    async fn version(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<CourseVersion>> {
        let row = VersionRow::query()
            .filter(VersionRow::tenant_id.eq(scope.id()) & VersionRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(CourseVersion::from))
    }

    async fn versions(&self, scope: TenantScope, course_id: u64) -> laravel::Result<Vec<CourseVersion>> {
        let rows = VersionRow::query()
            .filter(VersionRow::tenant_id.eq(scope.id()) & VersionRow::course_id.eq(course_id))
            .order_by(VersionRow::number.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(CourseVersion::from).collect())
    }

    async fn all_versions(&self, scope: TenantScope) -> laravel::Result<Vec<CourseVersion>> {
        let rows = VersionRow::query()
            .filter(VersionRow::tenant_id.eq(scope.id()))
            .order_by(VersionRow::number.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(CourseVersion::from).collect())
    }

    async fn describe_version(
        &self,
        scope: TenantScope,
        id: u64,
        title: &str,
        description: &str,
    ) -> laravel::Result<()> {
        let held = VersionRow::tenant_id.eq(scope.id()) & VersionRow::id.eq(id);
        update!(VersionRow::query().filter(held) {
            title: title.to_owned(),
            description: description.to_owned(),
        })
        .await?;

        Ok(())
    }

    async fn publish(
        &self,
        scope: TenantScope,
        course_id: u64,
        version_id: u64,
        on: Date,
        by_sub: &str,
    ) -> laravel::Result<()> {
        let held = VersionRow::tenant_id.eq(scope.id()) & VersionRow::id.eq(version_id);
        update!(VersionRow::query().filter(held) {
            status: VersionStatus::Published.as_str().to_owned(),
            published_on: Some(on),
            published_by_sub: Some(by_sub.to_owned()),
        })
        .await?;
        let course = CourseRow::tenant_id.eq(scope.id()) & CourseRow::id.eq(course_id);
        update!(CourseRow::query().filter(course) { published_version_id: Some(version_id) }).await?;

        Ok(())
    }

    async fn remove_version(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        // A draft takes its quiz with it.
        QuizRow::query()
            .filter(QuizRow::tenant_id.eq(scope.id()) & QuizRow::version_id.eq(id))
            .delete()
            .await?;
        LessonRow::query()
            .filter(LessonRow::tenant_id.eq(scope.id()) & LessonRow::version_id.eq(id))
            .delete()
            .await?;
        ChapterRow::query()
            .filter(ChapterRow::tenant_id.eq(scope.id()) & ChapterRow::version_id.eq(id))
            .delete()
            .await?;
        VersionRow::query()
            .filter(VersionRow::tenant_id.eq(scope.id()) & VersionRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn chapters(&self, scope: TenantScope, version_id: u64) -> laravel::Result<Vec<Chapter>> {
        let rows = ChapterRow::query()
            .filter(ChapterRow::tenant_id.eq(scope.id()) & ChapterRow::version_id.eq(version_id))
            .order_by(ChapterRow::position.asc())
            .order_by(ChapterRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Chapter::from).collect())
    }

    async fn chapter(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Chapter>> {
        let row = ChapterRow::query()
            .filter(ChapterRow::tenant_id.eq(scope.id()) & ChapterRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Chapter::from))
    }

    async fn add_chapter(
        &self,
        scope: TenantScope,
        version_id: u64,
        title: &str,
        position: u32,
    ) -> laravel::Result<u64> {
        let row = create!(ChapterRow {
            tenant_id: scope.id(),
            version_id: version_id,
            title: title.to_owned(),
            position: whole(position),
        })
        .await?;

        Ok(row.id)
    }

    async fn rename_chapter(&self, scope: TenantScope, id: u64, title: &str) -> laravel::Result<()> {
        let held = ChapterRow::tenant_id.eq(scope.id()) & ChapterRow::id.eq(id);
        update!(ChapterRow::query().filter(held) { title: title.to_owned() }).await?;

        Ok(())
    }

    async fn place_chapter(&self, scope: TenantScope, id: u64, position: u32) -> laravel::Result<()> {
        let held = ChapterRow::tenant_id.eq(scope.id()) & ChapterRow::id.eq(id);
        update!(ChapterRow::query().filter(held) { position: whole(position) }).await?;

        Ok(())
    }

    async fn remove_chapter(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        LessonRow::query()
            .filter(LessonRow::tenant_id.eq(scope.id()) & LessonRow::chapter_id.eq(id))
            .delete()
            .await?;
        ChapterRow::query()
            .filter(ChapterRow::tenant_id.eq(scope.id()) & ChapterRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn lessons(&self, scope: TenantScope, version_id: u64) -> laravel::Result<Vec<Lesson>> {
        let rows = LessonRow::query()
            .filter(LessonRow::tenant_id.eq(scope.id()) & LessonRow::version_id.eq(version_id))
            .order_by(LessonRow::position.asc())
            .order_by(LessonRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Lesson::from).collect())
    }

    async fn lesson(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Lesson>> {
        let row = LessonRow::query()
            .filter(LessonRow::tenant_id.eq(scope.id()) & LessonRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Lesson::from))
    }

    async fn lesson_counts(&self, scope: TenantScope, version_ids: &[u64]) -> laravel::Result<Vec<(u64, u32)>> {
        if version_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = LessonRow::query()
            .filter(LessonRow::tenant_id.eq(scope.id()) & LessonRow::version_id.is_in(version_ids.to_vec()))
            .get()
            .await?;
        let mut counts: HashMap<u64, u32> = HashMap::new();
        for row in rows {
            *counts.entry(row.version_id).or_default() += 1;
        }

        Ok(counts.into_iter().collect())
    }

    async fn add_lesson(
        &self,
        scope: TenantScope,
        version_id: u64,
        chapter_id: u64,
        kind: LessonKind,
        title: &str,
        position: u32,
        content: &LessonContent,
    ) -> laravel::Result<u64> {
        let file = content.file.as_ref();
        let row = create!(LessonRow {
            tenant_id: scope.id(),
            version_id: version_id,
            chapter_id: chapter_id,
            kind: kind.as_str().to_owned(),
            title: title.to_owned(),
            position: whole(position),
            body: content.body.clone(),
            url: content.url.clone(),
            file_path: file.map(|file| file.path.clone()),
            file_name: file.map(|file| file.name.clone()),
            file_mime: file.map(|file| file.mime.clone()),
            file_size: size(content),
        })
        .await?;

        Ok(row.id)
    }

    async fn update_lesson(
        &self,
        scope: TenantScope,
        id: u64,
        title: &str,
        content: &LessonContent,
    ) -> laravel::Result<()> {
        let held = LessonRow::tenant_id.eq(scope.id()) & LessonRow::id.eq(id);
        let file = content.file.as_ref();
        update!(LessonRow::query().filter(held) {
            title: title.to_owned(),
            body: content.body.clone(),
            url: content.url.clone(),
            file_path: file.map(|file| file.path.clone()),
            file_name: file.map(|file| file.name.clone()),
            file_mime: file.map(|file| file.mime.clone()),
            file_size: size(content),
        })
        .await?;

        Ok(())
    }

    async fn place_lesson(&self, scope: TenantScope, id: u64, position: u32) -> laravel::Result<()> {
        let held = LessonRow::tenant_id.eq(scope.id()) & LessonRow::id.eq(id);
        update!(LessonRow::query().filter(held) { position: whole(position) }).await?;

        Ok(())
    }

    async fn remove_lesson(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        LessonRow::query()
            .filter(LessonRow::tenant_id.eq(scope.id()) & LessonRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn file_in_use(&self, scope: TenantScope, path: &str) -> laravel::Result<bool> {
        let row = LessonRow::query()
            .filter(LessonRow::tenant_id.eq(scope.id()) & LessonRow::file_path.eq(path.to_owned()))
            .first()
            .await?;

        Ok(row.is_some())
    }
}
