//! Who is to learn a course, how they came to be, and how far they have got.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Whom a rule takes in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleTarget {
    Department(String),
    Branch(String),
    Position(String),
    /// Whoever joined on this day or after: orientation.
    NewHire {
        since: Date,
    },
}

impl RuleTarget {
    pub const fn kind(&self) -> Source {
        match self {
            Self::Department(_) => Source::Department,
            Self::Branch(_) => Source::Branch,
            Self::Position(_) => Source::Position,
            Self::NewHire { .. } => Source::NewHire,
        }
    }

    /// The department, branch or position; empty for new hires, who have one rule to a course.
    pub fn value(&self) -> &str {
        match self {
            Self::Department(name) | Self::Branch(name) | Self::Position(name) => name,
            Self::NewHire { .. } => "",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AssignmentRule {
    pub id: u64,
    pub course_id: u64,
    pub target: RuleTarget,
}

/// How an enrolment came to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Manual,
    Department,
    Branch,
    Position,
    NewHire,
    /// Assigned again because the certificate of an earlier round was running out.
    Renewal,
}

impl Source {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Department => "department",
            Self::Branch => "branch",
            Self::Position => "position",
            Self::NewHire => "new_hire",
            Self::Renewal => "renewal",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::Manual,
            Self::Department,
            Self::Branch,
            Self::Position,
            Self::NewHire,
            Self::Renewal,
        ]
        .into_iter()
        .find(|source| source.as_str() == name)
    }
}

/// One person on one version of a course. They stay on that version.
#[derive(Clone, Debug)]
pub struct Enrollment {
    pub id: u64,
    pub course_id: u64,
    pub version_id: u64,
    pub employee_id: u64,
    /// 1, and one more each time the course is to be taken again.
    pub round: u32,
    pub source: Source,
    pub assigned_on: Date,
    pub due_on: Option<Date>,
    pub completed_on: Option<Date>,
    /// Taken back by L&D, or left behind for a newer version. The row stays, so that a rule does
    /// not put it back.
    pub cancelled_on: Option<Date>,
    /// The enrolment on a newer version that took this one's place.
    pub moved_to_id: Option<u64>,
    /// Quiz attempts L&D allowed on top of the quiz's own.
    pub extra_attempts: u32,
    /// When the person was reminded that the due date was near, and when it being late was told to
    /// their manager and L&D. Each happens once.
    pub reminded_on: Option<Date>,
    pub escalated_on: Option<Date>,
}

#[derive(Clone, Debug)]
pub struct NewEnrollment {
    pub course_id: u64,
    pub version_id: u64,
    pub employee_id: u64,
    pub round: u32,
    pub source: Source,
    pub assigned_on: Date,
    pub due_on: Option<Date>,
    pub assigned_by_sub: Option<String>,
}

/// One lesson of one enrolment: there is one from the first time it is opened.
#[derive(Clone, Debug)]
pub struct Progress {
    pub enrollment_id: u64,
    pub lesson_id: u64,
    /// Time studied, in seconds.
    pub seconds: u32,
    pub last_beat_at: Timestamp,
    pub completed_on: Option<Date>,
}
