//! Chapters and lessons of a draft. Everything here refuses a published version.

use laravel::db;
use serde_json::{Value, json};

use super::manage_courses::{draft_of, note, release};
use crate::domains::lms::application::commands::{LessonDraft, LessonEdit, LessonUpload};
use crate::domains::lms::application::ports::{Ports, Shelf};
use crate::domains::lms::domain::repositories::CourseRepository;
use crate::domains::lms::domain::{
    AuditAction, Chapter, CourseRefusal, CourseVersion, Lesson, LessonContent, LessonFile, LessonKind, VersionStatus,
    policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CourseRefusal>>;

/// The version, held for this transaction, when it may still be changed.
async fn editable(
    ports: &impl Ports,
    scope: TenantScope,
    version_id: u64,
) -> laravel::Result<Result<CourseVersion, CourseRefusal>> {
    let Some(version) = ports.courses().version(scope, version_id).await? else {
        return Ok(Err(CourseRefusal::Unknown));
    };
    ports.courses().lock(scope, version.course_id).await?;
    // Read again: it may have been published while this waited.
    let Some(version) = ports.courses().version(scope, version_id).await? else {
        return Ok(Err(CourseRefusal::Unknown));
    };
    if version.status != VersionStatus::Draft {
        return Ok(Err(CourseRefusal::Frozen));
    }

    Ok(Ok(version))
}

/// The chapter and its draft, held for this transaction. The chapter is read once the course is
/// held: it may have been renamed or removed while this waited.
async fn chapter_of_draft(
    ports: &impl Ports,
    scope: TenantScope,
    id: u64,
) -> laravel::Result<Result<(Chapter, CourseVersion), CourseRefusal>> {
    let Some(chapter) = ports.courses().chapter(scope, id).await? else {
        return Ok(Err(CourseRefusal::Unknown));
    };
    let version = match editable(ports, scope, chapter.version_id).await? {
        Ok(version) => version,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let chapter = ports.courses().chapter(scope, id).await?;

    Ok(chapter.map(|chapter| (chapter, version)).ok_or(CourseRefusal::Unknown))
}

async fn changed(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    version: &CourseVersion,
    mut meta: Value,
    change: &str,
) -> laravel::Result<()> {
    meta["version_id"] = json!(version.id);
    meta["change"] = json!(change);

    note(
        ports,
        tenant,
        Some(user),
        AuditAction::ContentChanged,
        version.course_id,
        meta,
    )
    .await
}

/// A new last chapter of the course's draft.
pub async fn add_chapter(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64, title: &str) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let Some(title) = policies::title(title) else {
        return Ok(Err(CourseRefusal::BadTitle));
    };

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Some(draft) = draft_of(ports, scope, course_id).await? else {
            return Ok(Err(CourseRefusal::Frozen));
        };
        let chapters = ports.courses().chapters(scope, draft.id).await?;
        let position = chapters.iter().map(|one| one.position).max().unwrap_or(0) + 1;
        let id = ports.courses().add_chapter(scope, draft.id, &title, position).await?;
        changed(
            ports,
            tenant,
            user,
            &draft,
            json!({ "chapter_id": id }),
            "chapter_added",
        )
        .await?;

        Ok(Ok(id))
    })
    .await
}

pub async fn rename_chapter(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, title: &str) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(title) = policies::title(title) else {
        return Ok(Err(CourseRefusal::BadTitle));
    };

    db::transaction(async |_| {
        let (chapter, version) = match chapter_of_draft(ports, scope, id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if chapter.title == title {
            return Ok(Ok(()));
        }
        ports.courses().rename_chapter(scope, id, &title).await?;
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "chapter_id": id }),
            "chapter_renamed",
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn remove_chapter(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let removed = db::transaction(async |_| {
        let version = match chapter_of_draft(ports, scope, id).await? {
            Ok((_, version)) => version,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let paths: Vec<String> = ports
            .courses()
            .lessons(scope, version.id)
            .await?
            .into_iter()
            .filter(|lesson| lesson.chapter_id == id)
            .filter_map(|lesson| lesson.content.file.map(|file| file.path))
            .collect();
        ports.courses().remove_chapter(scope, id).await?;
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "chapter_id": id }),
            "chapter_removed",
        )
        .await?;

        Ok::<_, laravel::Error>(Ok(paths))
    })
    .await?;
    match removed {
        Ok(paths) => release(ports, scope, paths).await.map(Ok),
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// The ids in their new order once `id` has changed places with its neighbour. `None` when it is
/// already at that end.
fn swapped(mut ids: Vec<u64>, id: u64, up: bool) -> Option<Vec<u64>> {
    let at = ids.iter().position(|one| *one == id)?;
    let with = if up { at.checked_sub(1)? } else { at + 1 };
    (with < ids.len()).then(|| {
        ids.swap(at, with);
        ids
    })
}

pub async fn move_chapter(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, up: bool) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let version = match chapter_of_draft(ports, scope, id).await? {
            Ok((_, version)) => version,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let chapters = ports.courses().chapters(scope, version.id).await?;
        let Some(order) = swapped(chapters.iter().map(|one| one.id).collect(), id, up) else {
            return Ok(Ok(()));
        };
        for (position, one) in (1..).zip(order) {
            ports.courses().place_chapter(scope, one, position).await?;
        }
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "chapter_id": id }),
            "chapter_moved",
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// The words of a lesson, checked for its kind.
fn words(kind: LessonKind, body: Option<String>, url: Option<String>) -> Result<LessonContent, CourseRefusal> {
    let mut content = LessonContent::default();
    let body = body.map(|body| body.trim().to_owned()).filter(|body| !body.is_empty());
    if body
        .as_ref()
        .is_some_and(|body| body.chars().count() > policies::MAX_BODY)
    {
        return Err(CourseRefusal::BadBody);
    }
    match kind {
        LessonKind::Text => {
            content.body = Some(body.ok_or(CourseRefusal::BadBody)?);
        }
        LessonKind::Link => {
            content.url = Some(url.as_deref().and_then(policies::link).ok_or(CourseRefusal::BadLink)?);
            content.body = body;
        }
        // A note beside a file.
        _ => content.body = body,
    }

    Ok(content)
}

/// Keeps an upload after checking that it is what the lesson holds and not too large.
async fn stored(ports: &impl Ports, tenant: &Tenant, kind: LessonKind, upload: &LessonUpload) -> Done<LessonFile> {
    if upload.size > policies::max_bytes(kind) {
        return Ok(Err(CourseRefusal::FileTooLarge));
    }
    let Some(found) = ports
        .shelf()
        .inspect(&upload.path)
        .await?
        .filter(|found| found.lesson() == kind)
    else {
        return Ok(Err(CourseRefusal::WrongFile));
    };

    Ok(Ok(LessonFile {
        path: ports.shelf().keep(tenant, &upload.path).await?,
        name: policies::download_name(&upload.name, found.extension()),
        mime: found.mime().to_owned(),
        size: upload.size,
    }))
}

/// A new last lesson of a chapter. The file, if any, is kept first and dropped if nothing comes to
/// name it.
pub async fn add_lesson(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    chapter_id: u64,
    draft: LessonDraft,
) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let Some(title) = policies::title(&draft.title) else {
        return Ok(Err(CourseRefusal::BadTitle));
    };
    let mut content = match words(draft.kind, draft.body, draft.url) {
        Ok(content) => content,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if draft.kind.has_file() {
        let Some(upload) = &draft.file else {
            return Ok(Err(CourseRefusal::FileRequired));
        };
        content.file = match stored(ports, tenant, draft.kind, upload).await? {
            Ok(file) => Some(file),
            Err(refusal) => return Ok(Err(refusal)),
        };
    }
    let done = db::transaction(async |_| {
        let version = match chapter_of_draft(ports, scope, chapter_id).await? {
            Ok((_, version)) => version,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let position = ports
            .courses()
            .lessons(scope, version.id)
            .await?
            .iter()
            .filter(|lesson| lesson.chapter_id == chapter_id)
            .map(|lesson| lesson.position)
            .max()
            .unwrap_or(0)
            + 1;
        let id = ports
            .courses()
            .add_lesson(scope, version.id, chapter_id, draft.kind, &title, position, &content)
            .await?;
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "lesson_id": id }),
            "lesson_added",
        )
        .await?;

        Ok::<_, laravel::Error>(Ok(id))
    })
    .await;

    // Nothing points at the file when no row was written.
    if !matches!(done, Ok(Ok(_)))
        && let Some(file) = &content.file
    {
        ports.shelf().remove(&file.path).await?;
    }

    done
}

/// The lesson and its draft, held for this transaction. The lesson is read once the course is held:
/// what was saved while this waited is what gets changed.
async fn lesson_of_draft(
    ports: &impl Ports,
    scope: TenantScope,
    id: u64,
) -> laravel::Result<Result<(Lesson, CourseVersion), CourseRefusal>> {
    let Some(lesson) = ports.courses().lesson(scope, id).await? else {
        return Ok(Err(CourseRefusal::Unknown));
    };

    let version = match editable(ports, scope, lesson.version_id).await? {
        Ok(version) => version,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let lesson = ports.courses().lesson(scope, id).await?;

    Ok(lesson.map(|lesson| (lesson, version)).ok_or(CourseRefusal::Unknown))
}

pub async fn edit_lesson(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, edit: LessonEdit) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(title) = policies::title(&edit.title) else {
        return Ok(Err(CourseRefusal::BadTitle));
    };

    db::transaction(async |_| {
        let (lesson, version) = match lesson_of_draft(ports, scope, id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut content = match words(lesson.kind, edit.body.clone(), edit.url.clone()) {
            Ok(content) => content,
            Err(refusal) => return Ok(Err(refusal)),
        };
        content.file.clone_from(&lesson.content.file);
        if lesson.title == title && lesson.content == content {
            return Ok(Ok(()));
        }
        ports.courses().update_lesson(scope, id, &title, &content).await?;
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "lesson_id": id }),
            "lesson_changed",
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Puts another file in a lesson of a draft. A published version that shares the old one keeps it.
pub async fn replace_file(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, upload: LessonUpload) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.courses().lesson(scope, id).await? else {
        return Ok(Err(CourseRefusal::Unknown));
    };
    if !found.kind.has_file() {
        return Ok(Err(CourseRefusal::WrongFile));
    }
    let file = match stored(ports, tenant, found.kind, &upload).await? {
        Ok(file) => file,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let done = db::transaction(async |_| {
        let (lesson, version) = match lesson_of_draft(ports, scope, id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut content = lesson.content.clone();
        let old = content.file.replace(file.clone()).map(|old| old.path);
        ports
            .courses()
            .update_lesson(scope, id, &lesson.title, &content)
            .await?;
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "lesson_id": id }),
            "file_replaced",
        )
        .await?;

        Ok::<_, laravel::Error>(Ok(old))
    })
    .await;

    match done {
        Ok(Ok(old)) => release(ports, scope, old.into_iter().collect()).await.map(Ok),
        other => {
            ports.shelf().remove(&file.path).await?;
            other.map(|refused| refused.map(|_| ()))
        }
    }
}

pub async fn remove_lesson(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let removed = db::transaction(async |_| {
        let (lesson, version) = match lesson_of_draft(ports, scope, id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        ports.courses().remove_lesson(scope, id).await?;
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "lesson_id": id }),
            "lesson_removed",
        )
        .await?;

        Ok::<_, laravel::Error>(Ok(lesson.content.file.map(|file| file.path)))
    })
    .await?;
    match removed {
        Ok(path) => release(ports, scope, path.into_iter().collect()).await.map(Ok),
        Err(refusal) => Ok(Err(refusal)),
    }
}

pub async fn move_lesson(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, up: bool) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        let (lesson, version) = match lesson_of_draft(ports, scope, id).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let siblings = ports
            .courses()
            .lessons(scope, version.id)
            .await?
            .into_iter()
            .filter(|one| one.chapter_id == lesson.chapter_id)
            .map(|one| one.id)
            .collect();
        let Some(order) = swapped(siblings, id, up) else {
            return Ok(Ok(()));
        };
        for (position, one) in (1..).zip(order) {
            ports.courses().place_lesson(scope, one, position).await?;
        }
        changed(
            ports,
            tenant,
            user,
            &version,
            json!({ "lesson_id": id }),
            "lesson_moved",
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}
