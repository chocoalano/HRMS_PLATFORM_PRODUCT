//! Rows into the domain's values. A row with a word this code does not know is an error of the
//! data, so it is read as the most harmless value rather than stopping the page.

use super::records::{
    LmsAssignmentRule, LmsCertificate, LmsChapter, LmsCourse, LmsCourseVersion, LmsEnrollment, LmsLesson,
    LmsLessonProgress, LmsQuestion, LmsQuiz, LmsQuizAttempt, LmsQuizItem,
};
use crate::domains::lms::domain::{
    AssignmentRule, Attempt, AttemptStatus, Certificate, Chapter, Course, CourseSettings, CourseVersion, Enrollment,
    Lesson, LessonContent, LessonFile, LessonKind, Presented, Progress, Question, QuestionContent, QuestionKind, Quiz,
    QuizItem, QuizSettings, RuleTarget, Source, VersionStatus,
};

fn count(number: i32) -> u32 {
    u32::try_from(number).unwrap_or(0)
}

impl From<LmsCourse> for Course {
    fn from(row: LmsCourse) -> Self {
        Self {
            id: row.id,
            settings: CourseSettings {
                mandatory: row.mandatory,
                due_days: row.due_days.map(count),
                certificate: row.certificate,
                validity_months: row.validity_months.map(count),
                renew_days: count(row.renew_days),
            },
            archived: row.archived,
            published_version_id: row.published_version_id,
        }
    }
}

impl From<LmsCourseVersion> for CourseVersion {
    fn from(row: LmsCourseVersion) -> Self {
        Self {
            id: row.id,
            course_id: row.course_id,
            number: count(row.number),
            status: VersionStatus::parse(&row.status).unwrap_or(VersionStatus::Published),
            title: row.title,
            description: row.description,
            published_on: row.published_on,
        }
    }
}

impl From<LmsChapter> for Chapter {
    fn from(row: LmsChapter) -> Self {
        Self {
            id: row.id,
            version_id: row.version_id,
            title: row.title,
            position: count(row.position),
        }
    }
}

impl From<LmsLesson> for Lesson {
    fn from(row: LmsLesson) -> Self {
        let file = row.file_path.map(|path| LessonFile {
            path,
            name: row.file_name.unwrap_or_default(),
            mime: row.file_mime.unwrap_or_default(),
            size: row.file_size.and_then(|size| u64::try_from(size).ok()).unwrap_or(0),
        });

        Self {
            id: row.id,
            version_id: row.version_id,
            chapter_id: row.chapter_id,
            kind: LessonKind::parse(&row.kind).unwrap_or(LessonKind::Text),
            title: row.title,
            position: count(row.position),
            content: LessonContent {
                body: row.body,
                url: row.url,
                file,
            },
        }
    }
}

impl From<LmsAssignmentRule> for AssignmentRule {
    fn from(row: LmsAssignmentRule) -> Self {
        let target = match (row.kind.as_str(), row.joined_since) {
            ("department", _) => RuleTarget::Department(row.value),
            ("branch", _) => RuleTarget::Branch(row.value),
            ("position", _) => RuleTarget::Position(row.value),
            (_, since) => RuleTarget::NewHire {
                since: since.unwrap_or(laravel::time::civil::Date::MAX),
            },
        };

        Self {
            id: row.id,
            course_id: row.course_id,
            target,
        }
    }
}

impl From<LmsEnrollment> for Enrollment {
    fn from(row: LmsEnrollment) -> Self {
        Self {
            id: row.id,
            course_id: row.course_id,
            version_id: row.version_id,
            employee_id: row.employee_id,
            round: count(row.round),
            source: Source::parse(&row.source).unwrap_or(Source::Manual),
            assigned_on: row.assigned_on,
            due_on: row.due_on,
            completed_on: row.completed_on,
            cancelled_on: row.cancelled_on,
            moved_to_id: row.moved_to_id,
            extra_attempts: count(row.extra_attempts),
            reminded_on: row.reminded_on,
            escalated_on: row.escalated_on,
        }
    }
}

impl From<LmsLessonProgress> for Progress {
    fn from(row: LmsLessonProgress) -> Self {
        Self {
            enrollment_id: row.enrollment_id,
            lesson_id: row.lesson_id,
            seconds: count(row.seconds),
            last_beat_at: row.last_beat_at,
            completed_on: row.completed_on,
        }
    }
}

/// What a JSON column holds. A row this code cannot read holds nothing rather than stopping the
/// page: a quiz without questions cannot be passed or started.
fn listed<T: serde::de::DeserializeOwned + Default>(json: &str) -> T {
    serde_json::from_str(json).unwrap_or_default()
}

fn content(kind: &str, topic: String, text: String, options: &str, correct: i32) -> QuestionContent {
    QuestionContent {
        kind: QuestionKind::parse(kind).unwrap_or(QuestionKind::Choice),
        topic,
        text,
        options: listed(options),
        correct: u8::try_from(correct).unwrap_or(u8::MAX),
    }
}

impl From<LmsQuestion> for Question {
    fn from(row: LmsQuestion) -> Self {
        Self {
            id: row.id,
            content: content(&row.kind, row.topic, row.question, &row.options, row.correct),
            archived: row.archived,
        }
    }
}

impl From<LmsQuiz> for Quiz {
    fn from(row: LmsQuiz) -> Self {
        Self {
            version_id: row.version_id,
            settings: QuizSettings {
                pass_score: count(row.pass_score),
                time_limit_minutes: row.time_limit_minutes.map(count),
                max_attempts: count(row.max_attempts),
                draw: row.draw.map(count),
            },
            question_ids: listed(&row.question_ids),
        }
    }
}

impl From<LmsQuizItem> for QuizItem {
    fn from(row: LmsQuizItem) -> Self {
        Self {
            id: row.id,
            question_id: row.question_id,
            content: content(&row.kind, String::new(), row.question, &row.options, row.correct),
        }
    }
}

impl From<LmsQuizAttempt> for Attempt {
    fn from(row: LmsQuizAttempt) -> Self {
        let presented: Vec<(u64, Vec<u8>)> = listed(&row.presented);

        Self {
            id: row.id,
            enrollment_id: row.enrollment_id,
            employee_id: row.employee_id,
            version_id: row.version_id,
            number: count(row.number),
            status: AttemptStatus::parse(&row.status).unwrap_or(AttemptStatus::Expired),
            started_at: row.started_at,
            deadline_at: row.deadline_at,
            submitted_at: row.submitted_at,
            presented: presented
                .into_iter()
                .map(|(item, order)| Presented { item, order })
                .collect(),
            correct: count(row.correct_count),
            total: count(row.question_count),
            passed: row.passed,
        }
    }
}

impl From<LmsCertificate> for Certificate {
    fn from(row: LmsCertificate) -> Self {
        Self {
            id: row.id,
            serial: row.serial,
            enrollment_id: row.enrollment_id,
            course_id: row.course_id,
            version_id: row.version_id,
            employee_id: row.employee_id,
            employee_name: row.employee_name,
            employee_number: row.employee_number,
            course_title: row.course_title,
            version_number: count(row.version_number),
            score: row.score.map(count),
            issued_on: row.issued_on,
            expires_on: row.expires_on,
            renewed_on: row.renewed_on,
        }
    }
}
