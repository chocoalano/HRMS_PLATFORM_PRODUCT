//! Why a change is refused.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleRefusal {
    /// There is none such.
    Unknown,
    BadName,
    NameTaken,
    /// The last day is not after the first.
    BadPeriod,
    BadJoinDate,
    BadScope,
    /// Goals and competency do not add up to 100.
    BadWeights,
    BadRelationWeights,
    BadThreshold,
    BadCap,
    BadScale,
    /// Only the next step forward.
    BadStatus,
    /// The settings were fixed when the cycle opened, or it is over.
    Frozen,
    NoParticipants,
    /// Left, not started yet, or joined too late.
    NotEligible,
    AlreadyParticipant,
    /// Someone with goals is not taken out of a cycle.
    HasGoals,
    /// Someone taking part has no competency to be reviewed on, though competencies count.
    MissingCompetencies,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProposalRefusal {
    /// There is none such, or it is not theirs to see.
    Unknown,
    /// Peers are no longer chosen: reviews have opened, or goals are not yet being set.
    Closed,
    /// The cycle gives peers no weight.
    NotUsed,
    /// Themselves, their manager, someone who reports to them, or someone not working here.
    NotEligible,
    TooMany,
    /// Nobody answers their own.
    OwnRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewRefusal {
    /// There is none such, or it is not theirs to fill in.
    Unknown,
    /// Reviews are not open.
    Closed,
    Submitted,
    /// An answer names a competency the person is not reviewed on, or one twice.
    BadCompetency,
    BadScore,
    LongComment,
    /// Not every competency has a score.
    Incomplete,
    /// Results are shown only once reviews have closed.
    NotYet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalibrationRefusal {
    /// There is none such, or it is not theirs: not on the committee, outside their departments, or
    /// their own.
    Unknown,
    /// The cycle is not being calibrated.
    Closed,
    NoReason,
    LongReason,
    /// Not from 1 to 5.
    BadScore,
    /// Changed by someone else since it was opened.
    Stale,
    /// Not someone working here with an account.
    BadMember,
    /// No department named.
    BadDepartments,
    /// The committee is fixed once results are published.
    Frozen,
    /// Potential is given while reviews are open.
    PotentialClosed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultRefusal {
    /// There is no published result of theirs.
    Unknown,
    /// Already acknowledged, with another answer.
    Acknowledged,
    LongResponse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompetencyRefusal {
    Unknown,
    BadName,
    NameTaken,
    BadDescription,
    /// Not one description for each of the five points.
    BadLevels,
    /// A department or position was not named, or the same competency was chosen twice for it.
    BadTarget,
    /// The cycle's set is fixed once reviews start.
    Frozen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalRefusal {
    /// There is none such, or it is not theirs to see.
    Unknown,
    /// Not theirs to change.
    NotTheirs,
    /// The cycle is not taking goals now.
    Closed,
    BadTitle,
    BadDescription,
    BadWeight,
    /// A KPI has one measure, an objective one to ten.
    BadMeasures,
    BadTarget,
    BadUnit,
    /// The parent is not a goal above this one in the same cycle.
    BadParent,
    BadDepartment,
    /// The weights add up to this.
    WeightNot100(u32),
    /// Nothing to send.
    Empty,
    /// There is nothing waiting for an answer.
    NotWaiting,
    /// Nobody answers their own.
    OwnPlan,
    /// Returning needs to say why.
    NeedsNote,
    LongNote,
    /// A goal with recorded progress is kept.
    HasCheckins,
    /// Not a participant of the cycle.
    NotParticipant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckinRefusal {
    Unknown,
    NotTheirs,
    /// Progress is recorded while the cycle runs.
    NotRunning,
    /// The person's goals have not been approved.
    NotApproved,
    /// Neither a number nor a note.
    Empty,
    BadValue,
    /// Not a PDF, PNG or JPEG.
    BadFile,
    FileTooLarge,
    LongNote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeetingRefusal {
    /// There is none such, or it is not theirs.
    Unknown,
    /// Neither their manager nor one who reports to them, or not someone who can sign in.
    NotYourPair,
    BadTime,
    LongAgenda,
    LongNotes,
    /// The other person has changed it since it was opened.
    Stale,
    /// A cancelled meeting is not written in.
    Cancelled,
    /// The report no longer answers to this manager, so nothing new is added.
    Unpaired,
    BadTitle,
    /// An action item belongs to one of the two.
    BadOwner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackRefusal {
    /// There is none such, or it is not theirs.
    Unknown,
    Yourself,
    /// Not working here, or without an account to read it with.
    NotEligible,
    Empty,
    Long,
}
