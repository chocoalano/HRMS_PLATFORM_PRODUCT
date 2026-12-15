//! Why a salary or a setting was not kept.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayrollRefusal {
    UnknownEmployee,
    /// A wage of nothing.
    NoWage,
    BadCutoff,
    BadMonth,
}
