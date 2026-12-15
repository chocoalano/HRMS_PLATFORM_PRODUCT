//! Why attendance would not take something.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteRefusal {
    NotFound,
    NameTaken,
    UnknownBranch,
    /// People are still assigned to it.
    HasPeople,
    /// The person has no record, or has left.
    UnknownEmployee,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftRefusal {
    NotFound,
    CodeTaken,
    BadHours,
}

/// Why a roster was not changed. Nothing of the request is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RosterRefusal {
    NotFound,
    UnknownShift,
    UnknownEmployee,
    /// Someone outside the person's own reports.
    NotTheirs,
    BadPeriod,
    /// Two shifts of one person would run at the same time.
    Overlap {
        employee: String,
        date: String,
    },
    /// A day with punches on it stays as it was.
    Worked {
        employee: String,
        date: String,
    },
}

/// Why a punch was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PunchRefusal {
    /// The account has no record of someone still working.
    NotEmployee,
    /// Nobody has said where they may clock in.
    NoSite,
    /// Away from every site, with no reason given.
    Outside {
        site: String,
        distance_m: u32,
        radius_m: u32,
    },
    AlreadyIn,
    NotIn,
    /// The shift of today does not take clock-ins yet; the time it will, as the clocks there show it.
    TooEarly {
        opens: String,
    },
    /// One kept offline without saying when it was made.
    NoDeviceTime,
    /// The device's clock runs ahead of the server's.
    ClockAhead,
    KeptTooLong,
}

/// Why a correction was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorrectionRefusal {
    NotEmployee,
    /// A day in the future, or too long ago.
    OutOfReach,
    NoTimes,
    /// A time that has not come yet.
    NotYet,
    OutBeforeIn,
    UnknownShift,
    /// The day has more than one shift and none was named.
    WhichShift,
    AlreadyWaiting,
}

/// Why a request was not decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionRefusal {
    NotFound,
    /// Not theirs to decide, their own included.
    NotTheirs,
    Decided,
    /// A rejection says why.
    ReasonRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarRefusal {
    /// The day already has a holiday.
    DateTaken,
    UnknownWeek,
}

/// Why two shifts were not exchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwapRefusal {
    /// The account has no record of someone still working.
    NotEmployee,
    /// One of the two has left, or their account may not sign in.
    Departed,
    NotFound,
    /// Not the person's to answer.
    NotTheirs,
    /// Already answered, decided or cancelled.
    NotWaiting,
    /// The shift offered is not the person's own, or is not a shift.
    UnknownEntry,
    /// The one asked for is not a shift of someone in the same department.
    NotColleague,
    /// One of the two has already begun.
    Started,
    /// One of the two days already has times on it.
    Worked,
    /// The two are the same day and hours, so nothing would change.
    Same,
    /// Someone would be due twice at once.
    Overlap,
    /// Someone would take a shift on a day they are on leave.
    OnLeave,
    /// One of the two is already in another swap.
    Busy,
    ReasonRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachineRefusal {
    UnknownSite,
    /// The person has no record, or has left.
    UnknownEmployee,
    PinTaken,
}
