//! The rows of the learning tables. Only the repositories read and write them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// The most ids one query names: a statement takes 65,535 parameters in all.
pub const IDS_PER_QUERY: usize = 10_000;

#[model(table = "lms_courses")]
pub struct LmsCourse {
    pub id: u64,
    pub tenant_id: u64,
    pub mandatory: bool,
    pub due_days: Option<i32>,
    pub archived: bool,
    pub published_version_id: Option<u64>,
    pub client_key: Option<String>,
    pub created_by_sub: String,
    pub certificate: bool,
    pub validity_months: Option<i32>,
    pub renew_days: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_course_versions")]
pub struct LmsCourseVersion {
    pub id: u64,
    pub tenant_id: u64,
    pub course_id: u64,
    pub number: i32,
    pub status: String,
    pub title: String,
    pub description: String,
    pub published_on: Option<Date>,
    pub published_by_sub: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_chapters")]
pub struct LmsChapter {
    pub id: u64,
    pub tenant_id: u64,
    pub version_id: u64,
    pub title: String,
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_lessons")]
pub struct LmsLesson {
    pub id: u64,
    pub tenant_id: u64,
    pub version_id: u64,
    pub chapter_id: u64,
    pub kind: String,
    pub title: String,
    pub position: i32,
    pub body: Option<String>,
    pub url: Option<String>,
    pub file_path: Option<String>,
    pub file_name: Option<String>,
    pub file_mime: Option<String>,
    pub file_size: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_assignment_rules")]
pub struct LmsAssignmentRule {
    pub id: u64,
    pub tenant_id: u64,
    pub course_id: u64,
    pub kind: String,
    pub value: String,
    pub joined_since: Option<Date>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_enrollments")]
pub struct LmsEnrollment {
    pub id: u64,
    pub tenant_id: u64,
    pub course_id: u64,
    pub version_id: u64,
    pub employee_id: u64,
    pub round: i32,
    pub source: String,
    pub assigned_on: Date,
    pub due_on: Option<Date>,
    pub assigned_by_sub: Option<String>,
    pub completed_on: Option<Date>,
    pub cancelled_on: Option<Date>,
    pub extra_attempts: i32,
    pub reminded_on: Option<Date>,
    pub escalated_on: Option<Date>,
    #[default]
    pub moved_to_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_lesson_progress")]
pub struct LmsLessonProgress {
    pub id: u64,
    pub tenant_id: u64,
    pub enrollment_id: u64,
    pub lesson_id: u64,
    pub employee_id: u64,
    pub seconds: i32,
    pub last_beat_at: Timestamp,
    pub opened_on: Date,
    pub completed_on: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_questions")]
pub struct LmsQuestion {
    pub id: u64,
    pub tenant_id: u64,
    pub kind: String,
    pub topic: String,
    pub question: String,
    /// JSON list.
    pub options: String,
    pub correct: i32,
    pub archived: bool,
    pub client_key: Option<String>,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_quizzes")]
pub struct LmsQuiz {
    pub id: u64,
    pub tenant_id: u64,
    pub version_id: u64,
    pub pass_score: i32,
    pub time_limit_minutes: Option<i32>,
    pub max_attempts: i32,
    pub draw: Option<i32>,
    /// JSON list.
    pub question_ids: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_quiz_items")]
pub struct LmsQuizItem {
    pub id: u64,
    pub tenant_id: u64,
    pub version_id: u64,
    pub question_id: u64,
    pub kind: String,
    pub question: String,
    /// JSON list.
    pub options: String,
    pub correct: i32,
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_quiz_attempts")]
pub struct LmsQuizAttempt {
    pub id: u64,
    pub tenant_id: u64,
    pub enrollment_id: u64,
    pub employee_id: u64,
    pub version_id: u64,
    pub number: i32,
    pub status: String,
    pub started_at: Timestamp,
    pub deadline_at: Option<Timestamp>,
    pub submitted_at: Option<Timestamp>,
    /// JSON: `[[item, [order]]]`.
    pub presented: String,
    /// JSON: `[[item, answer]]`.
    pub answers: Option<String>,
    pub correct_count: i32,
    pub question_count: i32,
    pub passed: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "lms_certificates")]
pub struct LmsCertificate {
    pub id: u64,
    pub tenant_id: u64,
    pub serial: String,
    pub enrollment_id: u64,
    pub course_id: u64,
    pub version_id: u64,
    pub employee_id: u64,
    pub employee_name: String,
    pub employee_number: String,
    pub course_title: String,
    pub version_number: i32,
    pub score: Option<i32>,
    pub issued_on: Date,
    pub expires_on: Option<Date>,
    pub renewed_on: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
