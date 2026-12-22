//! The question bank, the quiz of a course version, and a person's attempts at it.
//!
//! A version keeps its own copy of the questions, taken when it is published: what is done to the
//! bank afterwards changes no quiz that people are taking or have taken.

use laravel::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionKind {
    /// Several answers, one of them right.
    Choice,
    /// True or false.
    Boolean,
}

impl QuestionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Choice => "choice",
            Self::Boolean => "boolean",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Choice, Self::Boolean]
            .into_iter()
            .find(|kind| kind.as_str() == name)
    }
}

/// What a question asks, the answers offered and which one is right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionContent {
    pub kind: QuestionKind,
    /// How L&D groups the bank; may be empty.
    pub topic: String,
    pub text: String,
    pub options: Vec<String>,
    pub correct: u8,
}

/// A question of the bank.
#[derive(Clone, Debug)]
pub struct Question {
    pub id: u64,
    pub content: QuestionContent,
    /// Not to be chosen for a quiz any more.
    pub archived: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuizSettings {
    /// The share of questions to answer rightly, in percent.
    pub pass_score: u32,
    pub time_limit_minutes: Option<u32>,
    pub max_attempts: u32,
    /// How many of the questions each attempt draws; all of them when empty.
    pub draw: Option<u32>,
}

/// The quiz of one version of a course.
#[derive(Clone, Debug)]
pub struct Quiz {
    pub version_id: u64,
    pub settings: QuizSettings,
    /// The bank questions chosen, which a new draft of the course starts from.
    pub question_ids: Vec<u64>,
}

impl Quiz {
    /// How many questions one attempt asks.
    pub fn asked(&self) -> u32 {
        let chosen = u32::try_from(self.question_ids.len()).unwrap_or(u32::MAX);

        self.settings.draw.map_or(chosen, |draw| draw.min(chosen))
    }
}

/// A question as a published version holds it.
#[derive(Clone, Debug)]
pub struct QuizItem {
    pub id: u64,
    pub question_id: u64,
    pub content: QuestionContent,
}

/// One question of an attempt: which, and the order its answers were shown in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presented {
    pub item: u64,
    pub order: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttemptStatus {
    Open,
    Submitted,
    /// The time ran out before the answers came in.
    Expired,
}

impl AttemptStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Submitted => "submitted",
            Self::Expired => "expired",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Open, Self::Submitted, Self::Expired]
            .into_iter()
            .find(|status| status.as_str() == name)
    }
}

#[derive(Clone, Debug)]
pub struct Attempt {
    pub id: u64,
    pub enrollment_id: u64,
    pub employee_id: u64,
    pub version_id: u64,
    /// 1 for the first.
    pub number: u32,
    pub status: AttemptStatus,
    pub started_at: Timestamp,
    pub deadline_at: Option<Timestamp>,
    pub submitted_at: Option<Timestamp>,
    pub presented: Vec<Presented>,
    pub correct: u32,
    pub total: u32,
    pub passed: bool,
}

#[derive(Clone, Debug)]
pub struct NewAttempt {
    pub enrollment_id: u64,
    pub employee_id: u64,
    pub version_id: u64,
    pub number: u32,
    pub started_at: Timestamp,
    pub deadline_at: Option<Timestamp>,
    pub presented: Vec<Presented>,
}

/// Where a person is with a quiz, over all their attempts at it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuizStanding {
    /// Attempts started.
    pub used: u32,
    pub allowed: u32,
    /// The best score in percent among those sent.
    pub best: Option<u32>,
    pub passed: bool,
    /// An attempt is waiting to be sent.
    pub open: bool,
}

impl QuizStanding {
    /// Nothing is left to try and it was not passed.
    pub const fn exhausted(&self) -> bool {
        !self.passed && !self.open && self.used >= self.allowed
    }
}

/// How an attempt ended.
#[derive(Clone, Debug)]
pub struct Closing {
    pub status: AttemptStatus,
    pub at: Timestamp,
    /// The answer given to each question, as the question itself numbers its answers.
    pub answers: Vec<(u64, Option<u8>)>,
    pub correct: u32,
    pub passed: bool,
}
