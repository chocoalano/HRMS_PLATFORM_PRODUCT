//! What people send to the use cases.

use std::path::PathBuf;

use laravel::time::civil::Date;

use crate::domains::lms::domain::{CourseSettings, LessonKind};

/// A new course. `client_key` is what the form was opened with.
#[derive(Clone, Debug)]
pub struct Creating {
    pub title: String,
    pub description: String,
    pub settings: CourseSettings,
    pub client_key: Option<String>,
}

/// A file as it came in, waiting where the upload was saved. What it is, the use case reads from the
/// contents; neither its name nor what the browser called it is trusted.
pub struct LessonUpload {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

/// What a lesson is to hold.
pub struct LessonDraft {
    pub kind: LessonKind,
    pub title: String,
    pub body: Option<String>,
    pub url: Option<String>,
    pub file: Option<LessonUpload>,
}

/// New words for a lesson; its file is replaced on its own.
pub struct LessonEdit {
    pub title: String,
    pub body: Option<String>,
    pub url: Option<String>,
}

/// People L&D assigns by hand. Without a due date of their own, the course's days decide.
pub struct Assigning {
    pub employee_ids: Vec<u64>,
    pub due_on: Option<Date>,
}

/// What a lesson says, kept out of the session when a form is refused: it may be long.
pub const LESSON_FIELDS: [&str; 1] = ["body"];

/// The right answer of a question, kept out of the session when its form is refused: it is the key
/// of a quiz.
pub const QUESTION_FIELDS: [&str; 1] = ["correct"];
