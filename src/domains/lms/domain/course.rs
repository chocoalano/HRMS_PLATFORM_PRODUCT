//! A course, its versions, and the chapters and lessons of each. A published version is never
//! changed: what comes after it is another version.

use laravel::time::civil::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionStatus {
    Draft,
    Published,
}

impl VersionStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Draft, Self::Published]
            .into_iter()
            .find(|status| status.as_str() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessonKind {
    Video,
    Pdf,
    Presentation,
    Link,
    Text,
}

impl LessonKind {
    pub const ALL: [Self; 5] = [Self::Video, Self::Pdf, Self::Presentation, Self::Link, Self::Text];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Pdf => "pdf",
            Self::Presentation => "presentation",
            Self::Link => "link",
            Self::Text => "text",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }

    /// Whether what is learnt is a file.
    pub const fn has_file(self) -> bool {
        matches!(self, Self::Video | Self::Pdf | Self::Presentation)
    }
}

/// What a file is, as its contents say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Mp4,
    Pdf,
    Pptx,
    Odp,
}

impl FileKind {
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Mp4 => "video/mp4",
            Self::Pdf => "application/pdf",
            Self::Pptx => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            Self::Odp => "application/vnd.oasis.opendocument.presentation",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Pdf => "pdf",
            Self::Pptx => "pptx",
            Self::Odp => "odp",
        }
    }

    /// The kind of lesson that may hold such a file.
    pub const fn lesson(self) -> LessonKind {
        match self {
            Self::Mp4 => LessonKind::Video,
            Self::Pdf => LessonKind::Pdf,
            Self::Pptx | Self::Odp => LessonKind::Presentation,
        }
    }
}

/// What is set about a course itself, which may change at any time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CourseSettings {
    pub mandatory: bool,
    /// Days from the assignment to the due date.
    pub due_days: Option<u32>,
    /// Whether completing the course gives a certificate.
    pub certificate: bool,
    /// How long a certificate holds; `None` when it does not run out.
    pub validity_months: Option<u32>,
    /// How many days before it runs out the course is assigned again.
    pub renew_days: u32,
}

#[derive(Clone, Debug)]
pub struct Course {
    pub id: u64,
    pub settings: CourseSettings,
    /// No longer assigned to anyone. Who is enrolled goes on learning.
    pub archived: bool,
    /// The version new enrolments get.
    pub published_version_id: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CourseVersion {
    pub id: u64,
    pub course_id: u64,
    pub number: u32,
    pub status: VersionStatus,
    pub title: String,
    pub description: String,
    pub published_on: Option<Date>,
}

#[derive(Clone, Debug)]
pub struct Chapter {
    pub id: u64,
    pub version_id: u64,
    pub title: String,
    pub position: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LessonFile {
    /// Where it is on the private disk.
    pub path: String,
    /// The name it is downloaded as.
    pub name: String,
    pub mime: String,
    pub size: u64,
}

/// What a lesson holds, by its kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LessonContent {
    /// Plain text, never markup.
    pub body: Option<String>,
    pub url: Option<String>,
    pub file: Option<LessonFile>,
}

#[derive(Clone, Debug)]
pub struct Lesson {
    pub id: u64,
    pub version_id: u64,
    pub chapter_id: u64,
    pub kind: LessonKind,
    pub title: String,
    pub position: u32,
    pub content: LessonContent,
}

/// A version with everything in it, in the order it is learnt.
#[derive(Clone, Debug)]
pub struct Outline {
    pub version: CourseVersion,
    pub chapters: Vec<(Chapter, Vec<Lesson>)>,
}

impl Outline {
    pub fn lessons(&self) -> impl Iterator<Item = &Lesson> {
        self.chapters.iter().flat_map(|(_, lessons)| lessons)
    }
}
