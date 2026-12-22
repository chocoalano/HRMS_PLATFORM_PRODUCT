//! Why leave was not asked, kept or decided.

use super::{Days, Ineligible};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaveRefusal {
    /// The account is not linked to a working employee record.
    NoRecord,
    UnknownType,
    UnknownEmployee,
    UnknownRequest,
    NameTaken,
    /// The range ends before it starts, or is longer than a year.
    BadRange,
    /// Every day in the range is a day off.
    NoWorkingDays,
    Ineligible(Ineligible),
    TooLong(u16),
    Overlaps,
    Insufficient(Days),
    /// The type is not one that may be asked by the half.
    NoHalfDay,
    /// Half a day is half of one date.
    HalfDayRange,
    /// Days are granted whole or by the half.
    NotHalves,
    /// The day is already a collective one.
    DayTaken,
    AttachmentRequired,
    /// Granting days of a type that keeps no balance.
    NoBalance,
    NothingToGrant,
    NoteRequired,
    NotPending,
    NotTheirs,
    /// It starts longer ago than leave may still be asked for.
    TooOld,
    /// Whoever it is about no longer works here on those days.
    Departed,
    /// Leave without pay on days of a locked payroll period: asking, agreeing to it and voiding it
    /// would each change pay that is already fixed.
    PeriodClosed,
    ClosedDecision,
    ClosedVoid,
    /// The balance no longer covers what waits to be approved.
    Short(Days),
}
