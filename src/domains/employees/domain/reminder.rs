//! When someone is told that something is about to run out.

use laravel::time::civil::Date;
use serde::Serialize;

/// How many days ahead of the last day a notice goes out, for papers and birthdays.
pub const STEPS: [i64; 4] = [30, 14, 7, 1];

/// An agreement is told of further ahead: deciding on it takes longer than renewing a paper.
pub const AGREEMENT_STEPS: [i64; 6] = [90, 60, 30, 14, 7, 1];

/// The notice that is due with `days_left` to go: the nearest of `steps` already reached, so that
/// one missed on its day still goes out. None while it is far off, or once it is over.
pub fn step(steps: &[i64], days_left: i64) -> Option<i64> {
    if days_left < 0 {
        return None;
    }

    steps.iter().copied().rev().find(|step| days_left <= *step)
}

/// One notice about one thing: what it is, its last day and the step it is for.
#[derive(Clone, Copy, Debug)]
pub struct Reminder {
    pub kind: &'static str,
    pub subject_id: u64,
    pub due_on: Date,
    pub step: i64,
}

/// From this many days before, a contract or paper is also put to those a level up.
pub const ESCALATE_FROM: i64 = 7;

/// One thing that is coming, as the email and the bell word it.
#[derive(Clone, Debug, Serialize)]
pub struct ReminderLine {
    pub employee_id: u64,
    pub sentence: String,
}
