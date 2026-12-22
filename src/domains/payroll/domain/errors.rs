//! Why a salary, a setting, or a step of a period was not taken.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayrollRefusal {
    UnknownEmployee,
    /// A wage of nothing.
    NoWage,
    BadCutoff,
    BadMonth,
    /// No period of that month has been previewed.
    UnknownCutoff,
    /// The period is not a preview any more: its figures are fixed, and only opening it again
    /// changes them.
    AlreadyFinal,
    /// There is no snapshot composed for the period to lock.
    NotPrepared,
    NotPreview,
    NotLocked,
    NotExported,
    /// The one who composed the preview may not also lock it.
    SamePerson,
    /// Something in the period still has to be settled.
    Blocked,
    /// What the snapshot carries changed since it was composed.
    Stale,
    NeedsReason,
    NeedsReference,
    /// Finance received another total than the snapshot's.
    TotalMismatch,
    /// The period was acknowledged already, with another reference.
    DuplicateAck,
    /// The period was acknowledged with this reference already, and another total.
    OtherTotal,
    UnknownException,
    AlreadyResolved,
    /// That decision does not fit that exception.
    BadResolution,
    /// The installment can no longer be moved or forgiven.
    Unresolvable,
    /// No hand-over was made under that key.
    UnknownExport,
    /// The hand-over is of a version the period has been opened again since.
    Superseded,
    /// The tenant has no accounting endpoint that is switched on, so nothing can be sent.
    NoEndpoint,
}
