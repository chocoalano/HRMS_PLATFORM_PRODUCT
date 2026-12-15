//! What a use case is asked to do.

pub use crate::domains::approvals::domain::NewRequest as Submission;
use crate::domains::approvals::domain::{Extra, OnOverdue};

/// What someone answers to the turn they were shown.
#[derive(Clone, Copy, Debug)]
pub struct Reply<'a> {
    /// The turn's level, so that an answer meant for one turn can't settle the next.
    pub level: u8,
    pub approved: bool,
    pub note: Option<&'a str>,
}

/// The rule HR sets for one kind of request.
#[derive(Clone, Copy, Debug)]
pub struct RuleChange {
    pub levels: u8,
    pub extra: Extra,
    pub hours: Option<u16>,
    pub on_overdue: OnOverdue,
}
