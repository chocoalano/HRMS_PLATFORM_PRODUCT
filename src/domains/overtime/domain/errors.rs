//! Why overtime was not asked or decided.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OvertimeRefusal {
    NoRecord,
    /// The position is at the level that earns no overtime.
    Exempt,
    TooOld,
    TooFar,
    /// The start and the end are the same or not clock times.
    BadTime,
    DayLimit,
    WeekLimit,
    Overlaps,
    /// Hours of a shift on a working day are already paid for.
    InsideShift,
    /// Whoever it is about no longer works here on that day.
    Departed,
    UnknownRequest,
    NotPending,
    NotTheirs,
}
