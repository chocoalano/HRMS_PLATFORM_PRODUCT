//! Courses and their versions: what L&D writes about one, publishing it, and drafting what comes
//! after. A published version is never changed, so whoever is enrolled on it keeps every lesson.

use std::collections::HashMap;

use laravel::db;
use serde_json::{Value, json};

use super::assign_courses;
use super::manage_quizzes::chosen;
use crate::domains::lms::application::commands::Creating;
use crate::domains::lms::application::ports::{Journal, Ports, Shelf};
use crate::domains::lms::domain::repositories::{CourseRepository, EnrollmentRepository, QuizRepository};
use crate::domains::lms::domain::{
    AuditAction, AuditEntry, COURSE_PUBLISHED, Course, CourseRefusal, CourseSettings, CourseVersion, Outline, Quiz,
    QuizItem, VersionStatus, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, CourseRefusal>>;

/// A course in L&D's list.
pub struct Summary {
    pub course: Course,
    /// The draft when there is one, else what is published.
    pub version: CourseVersion,
    pub has_draft: bool,
    /// Enrolments that were not taken back.
    pub enrolled: usize,
    pub completed: usize,
}

/// A course as its editor shows it.
pub struct Detail {
    pub course: Course,
    /// The newest first.
    pub versions: Vec<CourseVersion>,
    pub draft: Option<Outline>,
    pub published: Option<Outline>,
    /// The quiz being written with the draft.
    pub draft_quiz: Option<Quiz>,
    /// The published version's quiz, with the copies of its questions.
    pub published_quiz: Option<(Quiz, Vec<QuizItem>)>,
}

/// Records a change to a course. Call it in the transaction that makes it.
pub(super) async fn note(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    course_id: u64,
    mut meta: Value,
) -> laravel::Result<()> {
    meta["course_id"] = json!(course_id);
    let entry = AuditEntry {
        action,
        subject: format!("lms_course:{course_id}"),
        meta,
    };

    ports.journal().audit(tenant, actor, entry).await
}

/// The version with its chapters and lessons, in order.
pub async fn outline(ports: &impl Ports, scope: TenantScope, version: CourseVersion) -> laravel::Result<Outline> {
    let chapters = ports.courses().chapters(scope, version.id).await?;
    let mut lessons = ports.courses().lessons(scope, version.id).await?;
    let chapters = chapters
        .into_iter()
        .map(|chapter| {
            let (own, rest) = lessons.drain(..).partition(|lesson| lesson.chapter_id == chapter.id);
            lessons = rest;
            (chapter, own)
        })
        .collect();

    Ok(Outline { version, chapters })
}

/// Lets go of files that no lesson names any more. Call it after the change that dropped them.
pub(super) async fn release(ports: &impl Ports, scope: TenantScope, paths: Vec<String>) -> laravel::Result<()> {
    for path in paths {
        if !ports.courses().file_in_use(scope, &path).await? {
            ports.shelf().remove(&path).await?;
        }
    }

    Ok(())
}

async fn files_of(ports: &impl Ports, scope: TenantScope, version_id: u64) -> laravel::Result<Vec<String>> {
    Ok(ports
        .courses()
        .lessons(scope, version_id)
        .await?
        .into_iter()
        .filter_map(|lesson| lesson.content.file.map(|file| file.path))
        .collect())
}

fn words(title: &str, description: &str) -> Result<(String, String), CourseRefusal> {
    let Some(title) = policies::title(title) else {
        return Err(CourseRefusal::BadTitle);
    };
    let description = description.trim().to_owned();
    if description.chars().count() > policies::MAX_DESCRIPTION {
        return Err(CourseRefusal::LongDescription);
    }

    Ok((title, description))
}

/// A new course with an empty draft. The same form sent twice makes one.
pub async fn create(ports: &impl Ports, tenant: &Tenant, user: &User, asked: Creating) -> Done<u64> {
    let scope = TenantScope::of(tenant);
    let (title, description) = match words(&asked.title, &asked.description) {
        Ok(words) => words,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(refusal) = policies::settings(asked.settings) {
        return Ok(Err(refusal));
    }
    let key = asked.client_key.as_deref();
    let made = db::transaction(async |_| {
        if let Some(key) = key
            && let Some(made) = ports.courses().by_client_key(scope, &user.sub, key).await?
        {
            return Ok(made);
        }
        let course = ports.courses().add(scope, asked.settings, &user.sub, key).await?;
        ports
            .courses()
            .add_version(scope, course.id, 1, &title, &description)
            .await?;
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::CourseCreated,
            course.id,
            json!({}),
        )
        .await?;

        Ok::<_, laravel::Error>(course.id)
    })
    .await;

    match made {
        // The same form at the same moment.
        Err(error) if db::is_unique_violation(&error) => {
            let made = match key {
                Some(key) => ports.courses().by_client_key(scope, &user.sub, key).await?,
                None => None,
            };
            made.map_or(Err(error), |id| Ok(Ok(id)))
        }
        made => made.map(Ok),
    }
}

/// Whether it is mandatory and how long people get. Enrolments keep the due date they were given.
pub async fn set_settings(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    course_id: u64,
    settings: CourseSettings,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    if let Err(refusal) = policies::settings(settings) {
        return Ok(Err(refusal));
    }

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Some(course) = ports.courses().find(scope, course_id).await? else {
            return Ok(Err(CourseRefusal::Unknown));
        };
        if course.settings == settings {
            return Ok(Ok(()));
        }
        ports.courses().set_settings(scope, course_id, settings).await?;
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::CourseUpdated,
            course_id,
            json!({}),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// The version being written, when there is one.
pub(super) async fn draft_of(
    ports: &impl Ports,
    scope: TenantScope,
    course_id: u64,
) -> laravel::Result<Option<CourseVersion>> {
    Ok(ports
        .courses()
        .versions(scope, course_id)
        .await?
        .into_iter()
        .find(|version| version.status == VersionStatus::Draft))
}

/// The title and description of the draft.
pub async fn describe(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    course_id: u64,
    title: &str,
    description: &str,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let (title, description) = match words(title, description) {
        Ok(words) => words,
        Err(refusal) => return Ok(Err(refusal)),
    };

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        if ports.courses().find(scope, course_id).await?.is_none() {
            return Ok(Err(CourseRefusal::Unknown));
        }
        let Some(draft) = draft_of(ports, scope, course_id).await? else {
            return Ok(Err(CourseRefusal::Frozen));
        };
        if draft.title == title && draft.description == description {
            return Ok(Ok(()));
        }
        ports
            .courses()
            .describe_version(scope, draft.id, &title, &description)
            .await?;
        let meta = json!({ "version_id": draft.id });
        note(ports, tenant, Some(user), AuditAction::CourseUpdated, course_id, meta).await?;

        Ok(Ok(()))
    })
    .await
}

/// Removes a course nobody could have been enrolled on: one that was never published.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let removed = db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Some(course) = ports.courses().find(scope, course_id).await? else {
            return Ok(Err(CourseRefusal::Unknown));
        };
        if course.published_version_id.is_some() {
            return Ok(Err(CourseRefusal::Published));
        }
        let mut paths = Vec::new();
        for version in ports.courses().versions(scope, course_id).await? {
            paths.extend(files_of(ports, scope, version.id).await?);
        }
        ports.courses().remove(scope, course_id).await?;
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::CourseRemoved,
            course_id,
            json!({}),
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

/// An archived course is not assigned to anyone any more; who is enrolled goes on.
pub async fn set_archived(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    course_id: u64,
    archived: bool,
) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Some(course) = ports.courses().find(scope, course_id).await? else {
            return Ok(Err(CourseRefusal::Unknown));
        };
        if course.archived == archived {
            return Ok(Ok(()));
        }
        ports.courses().set_archived(scope, course_id, archived).await?;
        let action = if archived {
            AuditAction::CourseArchived
        } else {
            AuditAction::CourseRestored
        };
        note(ports, tenant, Some(user), action, course_id, json!({})).await?;

        Ok(Ok(()))
    })
    .await
}

/// Copies what is published into a new draft, to be changed. The lessons' files are shared until
/// one is replaced.
pub async fn draft_version(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Some(course) = ports.courses().find(scope, course_id).await? else {
            return Ok(Err(CourseRefusal::Unknown));
        };
        if draft_of(ports, scope, course_id).await?.is_some() {
            return Ok(Err(CourseRefusal::DraftExists));
        }
        let Some(published) = course.published_version_id else {
            return Ok(Err(CourseRefusal::NeverPublished));
        };
        let Some(published) = ports.courses().version(scope, published).await? else {
            return Ok(Err(CourseRefusal::Unknown));
        };
        let source = outline(ports, scope, published).await?;
        let draft = ports
            .courses()
            .add_version(
                scope,
                course_id,
                source.version.number + 1,
                &source.version.title,
                &source.version.description,
            )
            .await?;
        for (chapter, lessons) in &source.chapters {
            let copy = ports
                .courses()
                .add_chapter(scope, draft.id, &chapter.title, chapter.position)
                .await?;
            for lesson in lessons {
                ports
                    .courses()
                    .add_lesson(
                        scope,
                        draft.id,
                        copy,
                        lesson.kind,
                        &lesson.title,
                        lesson.position,
                        &lesson.content,
                    )
                    .await?;
            }
        }
        if let Some(quiz) = ports.quizzes().quiz(scope, source.version.id).await? {
            ports
                .quizzes()
                .save_quiz(scope, draft.id, quiz.settings, &quiz.question_ids)
                .await?;
        }
        let meta = json!({ "version_id": draft.id, "number": draft.number });
        note(ports, tenant, Some(user), AuditAction::VersionDrafted, course_id, meta).await?;

        Ok(Ok(()))
    })
    .await
}

/// Throws the draft away and keeps what is published.
pub async fn discard_draft(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let discarded = db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        let Some(course) = ports.courses().find(scope, course_id).await? else {
            return Ok(Err(CourseRefusal::Unknown));
        };
        if course.published_version_id.is_none() {
            return Ok(Err(CourseRefusal::NeverPublished));
        }
        let Some(draft) = draft_of(ports, scope, course_id).await? else {
            return Ok(Err(CourseRefusal::NoDraft));
        };
        let paths = files_of(ports, scope, draft.id).await?;
        ports.courses().remove_version(scope, draft.id).await?;
        let meta = json!({ "version_id": draft.id, "number": draft.number });
        note(ports, tenant, Some(user), AuditAction::DraftDiscarded, course_id, meta).await?;

        Ok::<_, laravel::Error>(Ok(paths))
    })
    .await?;
    match discarded {
        Ok(paths) => release(ports, scope, paths).await.map(Ok),
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// Freezes the draft and makes it what new enrolments get, then assigns those the course's rules
/// take in. Returns how many were assigned. Who is enrolled already stays on their version.
pub async fn publish(ports: &impl Ports, tenant: &Tenant, user: &User, course_id: u64) -> Done<u32> {
    let scope = TenantScope::of(tenant);
    let published = db::transaction(async |_| {
        ports.courses().lock(scope, course_id).await?;
        if ports.courses().find(scope, course_id).await?.is_none() {
            return Ok(Err(CourseRefusal::Unknown));
        }
        let Some(draft) = draft_of(ports, scope, course_id).await? else {
            return Ok(Err(CourseRefusal::NoDraft));
        };
        let draft = outline(ports, scope, draft).await?;
        if let Err(refusal) = policies::publishable(&draft) {
            return Ok(Err(refusal));
        }
        let version = &draft.version;
        // The questions as they are now are the ones this version asks, from here on.
        if let Some(quiz) = ports.quizzes().quiz(scope, version.id).await? {
            let Some(questions) = chosen(ports, scope, &quiz.question_ids).await? else {
                return Ok(Err(CourseRefusal::QuestionGone));
            };
            if policies::quiz(quiz.settings, questions.len()).is_err() {
                return Ok(Err(CourseRefusal::ShortQuiz));
            }
            for (at, question) in questions.iter().enumerate() {
                let position = u32::try_from(at).unwrap_or(u32::MAX);
                ports
                    .quizzes()
                    .add_item(scope, version.id, question.id, &question.content, position)
                    .await?;
            }
        }
        ports
            .courses()
            .publish(scope, course_id, version.id, tenancy::today(), &user.sub)
            .await?;
        let meta = json!({ "version_id": version.id, "number": version.number });
        note(
            ports,
            tenant,
            Some(user),
            AuditAction::VersionPublished,
            course_id,
            meta.clone(),
        )
        .await?;
        let subject = format!("lms_course:{course_id}");
        let mut payload = meta;
        payload["course_id"] = json!(course_id);
        ports
            .journal()
            .publish(tenant, Some(user), COURSE_PUBLISHED, &subject, payload)
            .await?;

        Ok::<_, laravel::Error>(Ok(()))
    })
    .await?;
    match published {
        Ok(()) => assign_courses::apply(ports, tenant, course_id).await.map(Ok),
        Err(refusal) => Ok(Err(refusal)),
    }
}

pub async fn list(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Summary>> {
    let mut versions: HashMap<u64, Vec<CourseVersion>> = HashMap::new();
    for version in ports.courses().all_versions(scope).await? {
        versions.entry(version.course_id).or_default().push(version);
    }
    let mut counts: HashMap<u64, (usize, usize)> = HashMap::new();
    for one in assign_courses::latest(ports.enrollments().all(scope).await?) {
        let count = counts.entry(one.course_id).or_default();
        count.0 += 1;
        count.1 += usize::from(one.completed_on.is_some());
    }

    Ok(ports
        .courses()
        .list(scope)
        .await?
        .into_iter()
        .filter_map(|course| {
            let mut own = versions.remove(&course.id).unwrap_or_default();
            own.sort_by_key(|version| version.number);
            let version = own.pop()?;
            let (enrolled, completed) = counts.get(&course.id).copied().unwrap_or_default();

            Some(Summary {
                has_draft: version.status == VersionStatus::Draft,
                course,
                version,
                enrolled,
                completed,
            })
        })
        .collect())
}

pub async fn detail(ports: &impl Ports, scope: TenantScope, course_id: u64) -> laravel::Result<Option<Detail>> {
    let Some(course) = ports.courses().find(scope, course_id).await? else {
        return Ok(None);
    };
    let versions = ports.courses().versions(scope, course_id).await?;
    let draft = match versions.iter().find(|one| one.status == VersionStatus::Draft) {
        Some(version) => Some(outline(ports, scope, version.clone()).await?),
        None => None,
    };
    let published = match versions.iter().find(|one| Some(one.id) == course.published_version_id) {
        Some(version) => Some(outline(ports, scope, version.clone()).await?),
        None => None,
    };

    let draft_quiz = match &draft {
        Some(outline) => ports.quizzes().quiz(scope, outline.version.id).await?,
        None => None,
    };
    let published_quiz = match &published {
        Some(outline) => match ports.quizzes().quiz(scope, outline.version.id).await? {
            Some(quiz) => Some((quiz, ports.quizzes().items(scope, outline.version.id).await?)),
            None => None,
        },
        None => None,
    };

    Ok(Some(Detail {
        course,
        versions,
        draft,
        published,
        draft_quiz,
        published_quiz,
    }))
}
