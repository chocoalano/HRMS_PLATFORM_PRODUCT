//! Why a requisition was not made, changed or moved.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequisitionRefusal {
    /// There is none such, or it is not theirs to see.
    Unknown,
    /// Only whoever asked may do this.
    NotTheirs,
    /// The account has no active employee record to ask as.
    NoRecord,
    BadTitle,
    BadPosition,
    BadDepartment,
    /// Zero, or more than one request may ask for.
    BadHeadcount,
    /// A salary range that is upside down, zero or negative.
    BadRange,
    BadReason,
    /// A target date in the past.
    BadDate,
    /// The status does not allow it.
    BadStatus,
    /// Below the number already hired.
    BelowHired,
    /// Below the number of candidates now in the hired stage.
    BelowPicked,
    /// Above the number that was agreed to.
    AboveApproved,
    /// Everyone it asked for is already hired.
    OverHeadcount,
    /// Closing needs a reason.
    NeedsReason,
    /// Whoever asked may not answer their own request.
    OwnRequest,
}

/// Why a candidate was not kept, changed or given something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateRefusal {
    /// There is none such.
    Unknown,
    BadName,
    BadEmail,
    BadPhone,
    /// Neither an email nor a phone number.
    NoContact,
    BadBirthDate,
    BadSourceNote,
    /// A consent obtained on a day still to come.
    ConsentFuture,
    /// A consent whose time has already run out.
    ConsentExpired,
    /// A signed form is the evidence, so it has to be uploaded.
    EvidenceRequired,
    /// Not a PDF, PNG or JPEG.
    BadEvidence,
    /// Not a PDF or DOCX, judged by what is in it.
    BadCv,
    /// Another record has this email, phone, or name and birth date.
    Duplicate(super::Match, u64),
    /// Two records that share nothing are not folded together.
    NotDuplicate,
    /// A hired or emptied record is not folded into another.
    CannotMerge,
    /// Either record has a request that still waits to be carried out.
    MergeWaiting,
    /// A consent from before the candidate took their consent back.
    ConsentBeforeRequest,
    /// A request from a day still to come.
    RequestFuture,
    /// One request already waits.
    RequestPending,
}

/// Why how long records are kept was not changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetentionRefusal {
    BadMonths,
}

/// Why a publication or a cost was not written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourcingRefusal {
    /// There is none such.
    Unknown,
    BadChannel,
    /// Not a web address.
    BadLink,
    /// A day still to come.
    BadDate,
    BadAmount,
    BadNote,
}

/// Why something in the pipeline was not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipelineRefusal {
    /// There is none such, or it is not theirs to see.
    Unknown,
    /// The requisition is not at a status that lets this happen.
    NotOpen,
    /// The candidate has no consent that holds today.
    NoConsent,
    /// The candidate was already made an employee.
    CandidateHired,
    /// Someone else moved the card since it was read.
    Stale,
    /// Rejecting needs a reason.
    NeedsReason,
    LongReason,
    /// As many are in the hired stage as the requisition asks for.
    HiredFull,
    /// The application has ended, or has not reached where this starts from.
    Ended,
    BadStageName,
    StageNameTaken,
    TooManyStages,
    /// A stage that still holds candidates.
    StageInUse,
    /// The last stage candidates can be on.
    LastStage,
    /// Hired and rejected stay where they are and cannot be removed.
    FixedStage,
    /// An order that does not name each stage once.
    BadOrder,
    BadTime,
    BadPlace,
    BadNote,
    BadCriteria,
    BadInterviewers,
    /// An interview that was called off.
    Cancelled,
    /// The candidate's record was cleared when its time ran out.
    Cleared,
    /// An interview that already has a scorecard cannot be called off.
    Scored,
    BadScore,
    /// A scorecard is handed in once, and not changed.
    AlreadyScored,
    /// The requisition has not ended.
    StillOpen,
}

/// Why an offer was not made, changed, sent or answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfferRefusal {
    /// There is none such.
    Unknown,
    /// The requisition is not open.
    NotOpen,
    /// The candidate has no consent that holds today.
    NoConsent,
    /// The application was rejected or withdrawn.
    Ended,
    /// The candidate was already made an employee.
    CandidateHired,
    /// The application already has one that stands.
    LiveOffer,
    /// The status does not allow it.
    BadStatus,
    BadTitle,
    BadSalary,
    /// A start date in the past.
    BadStart,
    /// An expiry date in the past.
    BadExpiry,
    /// The letter template is not there.
    NoTemplate,
    /// The letter asks for these values, which there are none of for a candidate.
    Missing(Vec<String>),
    /// Pay above the maximum is sent only once it is agreed to.
    NeedsApproval,
    /// Pay within the maximum is sent without asking.
    NoApprovalNeeded,
    /// An approver turned it down: it is changed before it is asked again.
    TurnedDown,
    /// The last day to accept it has passed.
    Expired,
    /// Hired and accepted offers already fill every seat of the requisition.
    NoSeat,
    NeedsReason,
    LongReason,
    /// Whoever asked for the approval may not answer it.
    OwnRequest,
}

/// Why a hired candidate was not made an employee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConversionRefusal {
    /// There is no such application.
    Unknown,
    /// The application is not on the hired stage.
    NotPicked,
    /// The candidate became an employee through another application.
    Hired,
    /// The candidate has no consent that holds today.
    NoConsent,
    /// The requisition was turned down, cancelled or never agreed to.
    Cancelled,
    /// Every seat is taken by someone hired or who accepted an offer.
    NoSeat,
    /// There is no accepted offer, and HR did not say to go on without one.
    NoOffer,
    /// Employee records hold this person already.
    Duplicate,
    /// Someone who left has these details, and HR did not say to make a new record anyway.
    Former,
    NumberTaken,
    EmailTaken,
    /// The NIK belongs to an employee who has not left.
    NikTaken,
    /// The employee to link to is not there.
    NoEmployee,
    /// The pay to record is not above zero.
    BadSalary,
}

/// Why an onboarding template or task was not changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingRefusal {
    /// There is none such within reach.
    Unknown,
    BadName,
    /// None, or more than fifty.
    BadItems,
    BadTitle,
    BadDue,
    BadDepartment,
    /// Someone who does not work here.
    BadOwner,
    /// A dependency on a task that is not there.
    BadDependency,
    /// Tasks that wait for each other.
    Circular,
    /// What it depends on is not done.
    Waiting,
    NeedsEvidence,
    /// Not a PDF, PNG or JPG.
    BadFile,
    FileTooLarge,
    LongNote,
}
