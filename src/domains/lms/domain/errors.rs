//! Why a change is refused.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CourseRefusal {
    /// There is none such.
    Unknown,
    BadTitle,
    LongDescription,
    /// A mandatory course has a due date.
    NeedsDueDays,
    BadDueDays,
    BadValidity,
    BadRenewDays,
    /// The certificate would be renewed more than half its validity ahead; this many days is the
    /// most.
    RenewsTooSoon(u32),
    /// A question of the quiz was archived since it was chosen.
    QuestionGone,
    /// The quiz draws more questions than it has.
    ShortQuiz,
    /// A published version stays as it was.
    Frozen,
    /// There is a draft already.
    DraftExists,
    /// There is no draft to publish or throw away.
    NoDraft,
    /// Only a course that was never published is removed, and only a course that was keeps a draft
    /// thrown away.
    Published,
    NeverPublished,
    NoLessons,
    EmptyChapter,
    /// A text lesson without its text, or with too much of it.
    BadBody,
    /// Not an `http` or `https` address.
    BadLink,
    FileRequired,
    /// The contents are not what this kind of lesson holds.
    WrongFile,
    FileTooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignRefusal {
    /// There is none such.
    Unknown,
    /// Nothing is published yet.
    NotPublished,
    Archived,
    /// No such person, or one who has left or has not started.
    NotEligible,
    /// Everyone named is enrolled already.
    AlreadyEnrolled,
    /// The due date is in the past.
    BadDueDate,
    BadRule,
    /// The rule is there already.
    DuplicateRule,
    /// Someone who finished keeps the record of it.
    Completed,
    /// Another attempt is given only to whoever has none left.
    AttemptsLeft,
    /// A newer version was published than the one people were to be moved to.
    VersionChanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudyRefusal {
    /// There is none such, or it is not theirs.
    Unknown,
    /// A lesson is marked done only after it was opened.
    NotOpened,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionRefusal {
    /// There is none such.
    Unknown,
    BadText,
    BadTopic,
    /// Fewer than two answers, more than six, one empty or too long, or two the same.
    BadOptions,
    BadCorrect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuizRefusal {
    /// There is none such.
    Unknown,
    /// A published version stays as it was.
    Frozen,
    BadPassScore,
    BadAttempts,
    BadTimeLimit,
    /// No question, or too many.
    BadQuestions,
    /// Drawing none, or more than are chosen.
    BadDraw,
    /// A question that is not in the bank, or was archived.
    UnknownQuestion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeRefusal {
    /// There is none such, or it is not theirs.
    Unknown,
    /// Every lesson is marked done first.
    LessonsFirst,
    /// Passed already; there is nothing to do again.
    Passed,
    NoAttemptsLeft,
    /// The answers came after the time ran out.
    TimeUp,
}
