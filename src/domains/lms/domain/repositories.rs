//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::{
    AssignmentRule, Attempt, Certificate, Chapter, Closing, Course, CourseSettings, CourseVersion, Enrollment, Lesson,
    LessonContent, LessonKind, NewAttempt, NewCertificate, NewEnrollment, Progress, Question, QuestionContent, Quiz,
    QuizItem, QuizSettings, RuleTarget,
};
use crate::shared::tenancy::TenantScope;

pub trait CourseRepository: Send + Sync {
    /// Makes changes to one course, its versions, rules and enrolments take turns until the
    /// transaction ends.
    fn lock(&self, scope: TenantScope, course_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        settings: CourseSettings,
        created_by_sub: &str,
        client_key: Option<&str>,
    ) -> impl Future<Output = laravel::Result<Course>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Course>>> + Send;

    /// The newest first.
    fn list(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Course>>> + Send;

    fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn set_settings(
        &self,
        scope: TenantScope,
        id: u64,
        settings: CourseSettings,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_archived(
        &self,
        scope: TenantScope,
        id: u64,
        archived: bool,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The course, its versions and what is in them, and its rules.
    fn remove(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn add_version(
        &self,
        scope: TenantScope,
        course_id: u64,
        number: u32,
        title: &str,
        description: &str,
    ) -> impl Future<Output = laravel::Result<CourseVersion>> + Send;

    fn version(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<CourseVersion>>> + Send;

    /// The newest first.
    fn versions(
        &self,
        scope: TenantScope,
        course_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<CourseVersion>>> + Send;

    fn all_versions(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<CourseVersion>>> + Send;

    fn describe_version(
        &self,
        scope: TenantScope,
        id: u64,
        title: &str,
        description: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Freezes the version and makes it the course's.
    fn publish(
        &self,
        scope: TenantScope,
        course_id: u64,
        version_id: u64,
        on: Date,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The version with its chapters and lessons.
    fn remove_version(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// In the order they are learnt.
    fn chapters(
        &self,
        scope: TenantScope,
        version_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Chapter>>> + Send;

    fn chapter(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Chapter>>> + Send;

    fn add_chapter(
        &self,
        scope: TenantScope,
        version_id: u64,
        title: &str,
        position: u32,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn rename_chapter(
        &self,
        scope: TenantScope,
        id: u64,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn place_chapter(
        &self,
        scope: TenantScope,
        id: u64,
        position: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The chapter with its lessons.
    fn remove_chapter(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every lesson of the version, in the order of their places.
    fn lessons(&self, scope: TenantScope, version_id: u64)
    -> impl Future<Output = laravel::Result<Vec<Lesson>>> + Send;

    fn lesson(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Lesson>>> + Send;

    /// How many lessons each of these versions has.
    fn lesson_counts(
        &self,
        scope: TenantScope,
        version_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<(u64, u32)>>> + Send;

    #[expect(clippy::too_many_arguments, reason = "a lesson's own columns")]
    fn add_lesson(
        &self,
        scope: TenantScope,
        version_id: u64,
        chapter_id: u64,
        kind: LessonKind,
        title: &str,
        position: u32,
        content: &LessonContent,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn update_lesson(
        &self,
        scope: TenantScope,
        id: u64,
        title: &str,
        content: &LessonContent,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn place_lesson(
        &self,
        scope: TenantScope,
        id: u64,
        position: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_lesson(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Whether any lesson of any version still names this file.
    fn file_in_use(&self, scope: TenantScope, path: &str) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait EnrollmentRepository: Send + Sync {
    fn rules(
        &self,
        scope: TenantScope,
        course_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<AssignmentRule>>> + Send;

    fn all_rules(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<AssignmentRule>>> + Send;

    fn rule(&self, scope: TenantScope, id: u64)
    -> impl Future<Output = laravel::Result<Option<AssignmentRule>>> + Send;

    fn add_rule(
        &self,
        scope: TenantScope,
        course_id: u64,
        target: &RuleTarget,
        created_by_sub: &str,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn remove_rule(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn enrollment(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Enrollment>>> + Send;

    /// Every round of everyone, cancelled ones too.
    fn of_course(
        &self,
        scope: TenantScope,
        course_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Enrollment>>> + Send;

    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Enrollment>>> + Send;

    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Enrollment>>> + Send;

    fn enroll(&self, scope: TenantScope, new: NewEnrollment) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Puts a cancelled enrolment back, on the version it was on.
    fn reinstate(
        &self,
        scope: TenantScope,
        id: u64,
        assigned_on: Date,
        due_on: Option<Date>,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn cancel(&self, scope: TenantScope, id: u64, on: Date) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Takes an enrolment back because `to`, on a newer version, takes its place.
    fn replace(
        &self,
        scope: TenantScope,
        id: u64,
        to: u64,
        on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// One more quiz attempt than the quiz gives.
    fn grant_attempt(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remind(&self, scope: TenantScope, id: u64, on: Date) -> impl Future<Output = laravel::Result<()>> + Send;

    fn escalate(&self, scope: TenantScope, id: u64, on: Date) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Notes the day everything was done, once. `false` when nothing was noted: it was done
    /// already, or taken back.
    fn complete(&self, scope: TenantScope, id: u64, on: Date) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn progress(
        &self,
        scope: TenantScope,
        enrollment_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Progress>>> + Send;

    /// Makes one person's study take turns until the transaction ends.
    fn lock_study(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// When the person last said they were studying, whatever they were studying.
    fn last_beat(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Timestamp>>> + Send;

    /// Adds `seconds` to a lesson of an enrolment, noting it as opened the first time, and returns
    /// its total.
    #[expect(clippy::too_many_arguments, reason = "who, what and when")]
    fn beat(
        &self,
        scope: TenantScope,
        employee_id: u64,
        enrollment_id: u64,
        lesson_id: u64,
        seconds: u32,
        now: Timestamp,
        today: Date,
    ) -> impl Future<Output = laravel::Result<u32>> + Send;

    /// Marks an opened lesson done. `false` when it was never opened.
    fn finish_lesson(
        &self,
        scope: TenantScope,
        enrollment_id: u64,
        lesson_id: u64,
        on: Date,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// The question bank, the quizzes of course versions, and the attempts at them.
pub trait QuizRepository: Send + Sync {
    /// The newest first.
    fn questions(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Question>>> + Send;

    fn question(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Question>>> + Send;

    fn add_question(
        &self,
        scope: TenantScope,
        content: &QuestionContent,
        created_by_sub: &str,
        client_key: Option<&str>,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn question_by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn update_question(
        &self,
        scope: TenantScope,
        id: u64,
        content: &QuestionContent,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_question_archived(
        &self,
        scope: TenantScope,
        id: u64,
        archived: bool,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn quiz(&self, scope: TenantScope, version_id: u64) -> impl Future<Output = laravel::Result<Option<Quiz>>> + Send;

    fn quizzes(
        &self,
        scope: TenantScope,
        version_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Quiz>>> + Send;

    /// Writes the version's quiz, in place of the one it had.
    fn save_quiz(
        &self,
        scope: TenantScope,
        version_id: u64,
        settings: QuizSettings,
        question_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The version's quiz and the copies of its questions.
    fn remove_quiz(&self, scope: TenantScope, version_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The copies a published version holds, in order.
    fn items(&self, scope: TenantScope, version_id: u64)
    -> impl Future<Output = laravel::Result<Vec<QuizItem>>> + Send;

    fn add_item(
        &self,
        scope: TenantScope,
        version_id: u64,
        question_id: u64,
        content: &QuestionContent,
        position: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The first first.
    fn attempts(
        &self,
        scope: TenantScope,
        enrollment_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Attempt>>> + Send;

    fn attempt(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Attempt>>> + Send;

    /// Every attempt nobody has sent yet.
    fn open_attempts(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Attempt>>> + Send;

    fn add_attempt(&self, scope: TenantScope, new: NewAttempt) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Ends an open attempt. `false` when it was ended already.
    fn close_attempt(
        &self,
        scope: TenantScope,
        id: u64,
        closing: &Closing,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait CertificateRepository: Send + Sync {
    fn add(&self, scope: TenantScope, new: NewCertificate) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Certificate>>> + Send;

    fn by_serial(
        &self,
        scope: TenantScope,
        serial: &str,
    ) -> impl Future<Output = laravel::Result<Option<Certificate>>> + Send;

    fn of_enrollments(
        &self,
        scope: TenantScope,
        enrollment_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Certificate>>> + Send;

    /// The newest first.
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Certificate>>> + Send;

    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Certificate>>> + Send;

    /// Those that run out on some day and whose course was not assigned again yet.
    fn to_renew(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Certificate>>> + Send;

    fn renewed(&self, scope: TenantScope, id: u64, on: Date) -> impl Future<Output = laravel::Result<()>> + Send;
}
