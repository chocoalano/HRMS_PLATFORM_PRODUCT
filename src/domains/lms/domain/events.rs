//! What is kept about a change, and what the rest of the platform is told. Neither carries a word
//! of a lesson.

use serde_json::Value;

pub const COURSE_PUBLISHED: &str = "hrms.lms.course_published.v1";
pub const COURSE_ASSIGNED: &str = "hrms.lms.course_assigned.v1";
pub const COURSE_COMPLETED: &str = "hrms.lms.course_completed.v1";
pub const CERTIFICATE_ISSUED: &str = "hrms.lms.certificate_issued.v1";

#[derive(Clone, Copy, Debug)]
pub enum AuditAction {
    CourseCreated,
    CourseUpdated,
    CourseRemoved,
    CourseArchived,
    CourseRestored,
    VersionDrafted,
    DraftDiscarded,
    VersionPublished,
    ContentChanged,
    RuleAdded,
    RuleRemoved,
    Assigned,
    EnrollmentCancelled,
    LearnersMoved,
    CourseCompleted,
    QuestionCreated,
    QuestionUpdated,
    QuestionArchived,
    QuestionRestored,
    QuizSaved,
    QuizRemoved,
    QuizStarted,
    QuizSubmitted,
    QuizExpired,
    AttemptGranted,
    CertificateIssued,
    CertificateDownloaded,
    Reminded,
    Escalated,
    ReportExported,
}

impl AuditAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CourseCreated => "lms.course_created",
            Self::CourseUpdated => "lms.course_updated",
            Self::CourseRemoved => "lms.course_removed",
            Self::CourseArchived => "lms.course_archived",
            Self::CourseRestored => "lms.course_restored",
            Self::VersionDrafted => "lms.version_drafted",
            Self::DraftDiscarded => "lms.draft_discarded",
            Self::VersionPublished => "lms.version_published",
            Self::ContentChanged => "lms.content_changed",
            Self::RuleAdded => "lms.rule_added",
            Self::RuleRemoved => "lms.rule_removed",
            Self::Assigned => "lms.course_assigned",
            Self::EnrollmentCancelled => "lms.enrollment_cancelled",
            Self::LearnersMoved => "lms.enrollments_moved",
            Self::CourseCompleted => "lms.course_completed",
            Self::QuestionCreated => "lms.question_created",
            Self::QuestionUpdated => "lms.question_updated",
            Self::QuestionArchived => "lms.question_archived",
            Self::QuestionRestored => "lms.question_restored",
            Self::QuizSaved => "lms.quiz_saved",
            Self::QuizRemoved => "lms.quiz_removed",
            Self::QuizStarted => "lms.quiz_started",
            Self::QuizSubmitted => "lms.quiz_submitted",
            Self::QuizExpired => "lms.quiz_expired",
            Self::AttemptGranted => "lms.attempt_granted",
            Self::CertificateIssued => "lms.certificate_issued",
            Self::CertificateDownloaded => "lms.certificate_downloaded",
            Self::Reminded => "lms.deadline_reminded",
            Self::Escalated => "lms.overdue_escalated",
            Self::ReportExported => "lms.report_exported",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub action: AuditAction,
    pub subject: String,
    pub meta: Value,
}
