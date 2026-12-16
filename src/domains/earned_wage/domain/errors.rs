//! Why a withdrawal, a setting, or a step of one was not taken.

use crate::domains::integrations::UrlRefusal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EarnedWageRefusal {
    /// The tenant has not switched earned wage access on.
    NotEnabled,
    /// The account is not linked to an employee who still works here.
    NoRecord,
    /// Not employed long enough.
    NotEligible,
    /// No salary is recorded, so nothing earned can be worked out.
    NoWage,
    /// The terms in force have not been agreed to.
    NeedsConsent,
    /// The terms the person agreed to are not the ones in force now.
    StaleTerms,
    BadAmount,
    /// A withdrawal is asked for under no key, which would let the same one be asked twice.
    BadKey,
    BelowMinimum,
    AboveMaximum,
    TooManyInPeriod,
    OverLimit,
    BadPolicy,
    /// Switching on takes saying that the company holds the licence and the provider agreement.
    NeedsDeclaration,
    BadProvider,
    /// An http provider is chosen with no address to send to.
    NeedsUrl,
    BadUrl(UrlRefusal),
    /// A first save of an http provider needs a secret, and a new one needs enough characters.
    WeakSecret,
    UnknownWithdrawal,
    /// That step is not for a withdrawal in this state.
    WrongState,
    NeedsReason,
    /// A withdrawal that is not a failed repayment cannot be moved or forgiven.
    NotFailed,
}
