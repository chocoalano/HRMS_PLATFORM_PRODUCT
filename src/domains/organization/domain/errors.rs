//! Why the structure would not take a change.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureRefusal {
    NotFound,
    CodeTaken,
    NameTaken,
    ParentUnknown,
    /// The parent is the department itself or one under it.
    ParentLoop,
    DepartmentUnknown,
    /// The head named is nobody who works here.
    HeadUnknown,
    HasDepartments,
    HasPositions,
    HasPeople,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineRefusal {
    NotFound,
    EmployeeGone,
    ManagerGone,
    /// A dotted line needs someone to run to.
    ManagerMissing,
    Itself,
    Cycle,
    /// The same proposal is waiting, or the line already holds.
    Duplicate,
    NotPending,
    /// Whoever proposed it can't decide it.
    OwnProposal,
    /// Nobody decides who they themselves report to.
    OwnRecord,
    /// Only a dotted line ends without another taking its place.
    NotMatrix,
    BadPeriod,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelegationRefusal {
    NotFound,
    Gone,
    Itself,
    BadPeriod,
    Overlap,
}

/// Why an announcement was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnouncementRefusal {
    NotFound,
    Withdrawn,
    UnknownBranch,
    UnknownDepartment,
    PublishInPast,
    PollLocked,
    UnknownOption,
}

/// Why the company's time zone would not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneRefusal {
    /// Not the name of a place in the IANA database.
    Unknown,
    /// Periods are locked or exported and not yet acknowledged, and the person has not said they
    /// know what a change does to them. The number is how many.
    PeriodsFixed(usize),
}
