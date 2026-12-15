//! Why something was not done with a request.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalRefusal {
    NotFound,
    /// Already answered or taken back.
    NotPending,
    NotTheirs,
    /// The answer was meant for a turn that has passed.
    Stale,
    ReasonRequired,
}
