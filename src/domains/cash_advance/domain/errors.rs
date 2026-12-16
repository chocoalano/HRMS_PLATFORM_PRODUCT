//! Why an advance was not asked, decided, or paid.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CashAdvanceRefusal {
    NoRecord,
    NotEligible,
    /// No salary is recorded, so no ceiling can be worked out.
    NoSalary,
    BadAmount,
    OverCeiling,
    BadTenor,
    TooManyOpen,
    BadTerms,
    BadDate,
    UnknownAdvance,
    UnknownInstallment,
    NotPending,
    NotTheirs,
    NotApproved,
    NotActive,
    /// An installment is carried by a payroll period, which settles it.
    InPayroll,
    /// Only a failed installment may be moved or waived.
    NotFailed,
    NeedsReason,
    /// A yearly rate above what the terms allow, or terms that allow what is not allowed at all.
    BadInterest,
}
