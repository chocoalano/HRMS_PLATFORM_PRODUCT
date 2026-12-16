//! Why a claim or a category was not kept.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReimbursementRefusal {
    NoRecord,
    UnknownCategory,
    Archived,
    NotEligible,
    /// An amount of nothing or less, or one too large to add up.
    BadAmount,
    FutureDate,
    TooOld,
    NeedsReceipt,
    BadReceipt,
    OverClaimLimit,
    OverMonthLimit,
    OverYearLimit,
    DuplicateReceipt,
    DuplicateClaim,
    DuplicateName,
    /// A limit of nothing or less.
    BadLimit,
    UnknownClaim,
    NotPending,
    NotTheirs,
    NotApproved,
    /// Already carried by a payroll period.
    InPayroll,
    /// An approved amount of nothing, or more than was asked.
    BadApprovedAmount,
    /// Agreeing to less than was asked, without saying why.
    NeedsReason,
}
