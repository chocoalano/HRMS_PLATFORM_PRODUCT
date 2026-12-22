//! Learning: courses of chapters and lessons, their published versions, who they are assigned to by
//! hand or by rule, and how far each person has come, with the time they studied.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It reads
//! people, their departments, branches and positions from the organization.

// The folders below are declared here, so that they hold only what the architecture draws.

pub mod delivery {
    pub mod http {
        pub mod handlers;
        pub mod requests;
        pub mod responses;
    }
}

mod application {
    pub mod commands;
    pub mod jobs;
    pub mod ports;

    pub mod services {
        pub mod assign_courses;
        pub mod certify;
        pub mod chase_learning;
        pub mod manage_content;
        pub mod manage_courses;
        pub mod manage_questions;
        pub mod manage_quizzes;
        pub mod report_learning;
        pub mod share_figures;
        pub mod study;
        pub mod take_quiz;
    }
}

mod domain {
    mod certificate;
    mod course;
    mod enrollment;
    pub mod errors;
    mod events;
    pub mod policies;
    mod quiz;
    pub mod repositories;

    pub use certificate::{Certificate, NewCertificate};
    pub use course::{
        Chapter, Course, CourseSettings, CourseVersion, FileKind, Lesson, LessonContent, LessonFile, LessonKind,
        Outline, VersionStatus,
    };
    pub use enrollment::{AssignmentRule, Enrollment, NewEnrollment, Progress, RuleTarget, Source};
    pub use errors::{AssignRefusal, CourseRefusal, QuestionRefusal, QuizRefusal, StudyRefusal, TakeRefusal};
    pub use events::{
        AuditAction, AuditEntry, CERTIFICATE_ISSUED, COURSE_ASSIGNED, COURSE_COMPLETED, COURSE_PUBLISHED,
    };
    pub use quiz::{
        Attempt, AttemptStatus, Closing, NewAttempt, Presented, Question, QuestionContent, QuestionKind, Quiz,
        QuizItem, QuizSettings, QuizStanding,
    };
}

mod infrastructure {
    pub mod bell_team;
    pub mod lesson_shelf;
    pub mod mappers;
    pub mod named_records;
    pub mod postgres_certificate_repository;
    pub mod postgres_course_repository;
    pub mod postgres_enrollment_repository;
    pub mod postgres_quiz_repository;
    pub mod records;
    pub mod tenant_journal;
}

use infrastructure::bell_team::BellTeam;
use infrastructure::lesson_shelf::LessonShelf;
use infrastructure::postgres_certificate_repository::PostgresCertificateRepository;
use infrastructure::postgres_course_repository::PostgresCourseRepository;
use infrastructure::postgres_enrollment_repository::PostgresEnrollmentRepository;
use infrastructure::postgres_quiz_repository::PostgresQuizRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use infrastructure::named_records::RuleNames;

pub use application::commands::{
    Assigning, Creating, LESSON_FIELDS, LessonDraft, LessonEdit, LessonUpload, QUESTION_FIELDS,
};
pub use application::ports::{Journal, Ports, Shelf, Team};
pub use application::services::assign_courses;
pub use application::services::assign_courses::Enrollee;
pub use application::services::certify;
pub use application::services::chase_learning;
pub use application::services::manage_content;
pub use application::services::manage_courses;
pub use application::services::manage_courses::{Detail, Summary};
pub use application::services::manage_questions;
pub use application::services::manage_quizzes;
pub use application::services::report_learning;
pub use application::services::share_figures;
pub use application::services::study;
pub use application::services::study::{Finished, Learner, Learning, Studying};
pub use application::services::take_quiz;

pub use domain::policies;
pub use domain::repositories::{CertificateRepository, CourseRepository, EnrollmentRepository, QuizRepository};
pub use domain::{
    AssignRefusal, AssignmentRule, Attempt, AttemptStatus, Certificate, Chapter, Closing, Course, CourseRefusal,
    CourseSettings, CourseVersion, Enrollment, FileKind, Lesson, LessonContent, LessonFile, LessonKind, NewAttempt,
    NewCertificate, NewEnrollment, Outline, Presented, Progress, Question, QuestionContent, QuestionKind,
    QuestionRefusal, Quiz, QuizItem, QuizRefusal, QuizSettings, QuizStanding, RuleTarget, Source, StudyRefusal,
    TakeRefusal, VersionStatus,
};

/// The tables, for tests that look at what is kept. The application goes through the repositories.
#[cfg(test)]
pub mod records {
    pub use super::infrastructure::records::{LmsLessonProgress, LmsQuizAttempt};
}

/// The ports the use cases work through: the tenant's database, its files and the organization's.
pub fn ports() -> impl Ports {
    Wired {
        courses: PostgresCourseRepository,
        enrollments: PostgresEnrollmentRepository,
        quizzes: PostgresQuizRepository,
        certificates: PostgresCertificateRepository,
        shelf: LessonShelf,
        team: BellTeam,
        journal: TenantJournal,
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    courses: PostgresCourseRepository,
    enrollments: PostgresEnrollmentRepository,
    quizzes: PostgresQuizRepository,
    certificates: PostgresCertificateRepository,
    shelf: LessonShelf,
    team: BellTeam,
    journal: TenantJournal,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Courses = PostgresCourseRepository;
    type Enrollments = PostgresEnrollmentRepository;
    type Quizzes = PostgresQuizRepository;
    type Certificates = PostgresCertificateRepository;
    type Shelf = LessonShelf;
    type Team = BellTeam;
    type Journal = TenantJournal;

    fn courses(&self) -> &Self::Courses {
        &self.courses
    }

    fn enrollments(&self) -> &Self::Enrollments {
        &self.enrollments
    }

    fn quizzes(&self) -> &Self::Quizzes {
        &self.quizzes
    }

    fn certificates(&self) -> &Self::Certificates {
        &self.certificates
    }

    fn shelf(&self) -> &Self::Shelf {
        &self.shelf
    }

    fn team(&self) -> &Self::Team {
        &self.team
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod flow_tests;
    mod move_tests;
    mod policy_tests;
    mod quiz_tests;
    mod race_tests;
    mod repository_tests;
    mod service_tests;
    mod share_figures_tests;
}
