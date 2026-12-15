//! Who is asked, and who may answer.

use std::collections::HashSet;

use laravel::time::{Timestamp, ToSpan};

use super::{Actor, Extra, Pool, Request, Turn};
use crate::domains::organization::Route;

pub const MAX_LEVELS: u8 = 2;
/// Thirty days.
pub const MAX_HOURS: u16 = 720;

/// When a turn that begins at `start` is late.
pub fn due(start: Timestamp, hours: Option<u16>) -> laravel::Result<Option<Timestamp>> {
    Ok(match hours {
        Some(hours) => Some(start.checked_add(i64::from(hours).hours())?),
        None => None,
    })
}

/// Half of the time has gone by, which is when the one asked is reminded.
pub fn half_gone(now: Timestamp, due: Timestamp, hours: u16) -> laravel::Result<bool> {
    Ok(now >= due.checked_sub((i64::from(hours) * 30).minutes())?)
}

/// The turns of a request: as many of the route's approvers as the rule asks, each as
/// `(approver, standing in for)`. An approver without an account, or no approver at all, is HR's
/// turn, so that nothing waits without someone who can answer it.
pub fn plan(route: &Route, with_account: &HashSet<u64>, levels: u8) -> Vec<(Option<u64>, Option<u64>)> {
    let mut turns: Vec<(Option<u64>, Option<u64>)> = route
        .steps
        .iter()
        .take(usize::from(levels.clamp(1, MAX_LEVELS)))
        .map(|step| {
            if with_account.contains(&step.employee_id) {
                (Some(step.employee_id), step.standing_in_for)
            } else {
                (None, None)
            }
        })
        .collect();
    turns.dedup_by(|one, before| one.0.is_none() && before.0.is_none());
    if turns.is_empty() {
        turns.push((None, None));
    }

    turns
}

/// The managers' turns, then those the rule adds: the department head, HR and Finance, in that
/// order. A head who is already asked, or whom the request is about, is not asked for again, and two
/// turns for HR in a row are one.
pub fn with_extra_turns(
    managers: Vec<(Option<u64>, Option<u64>)>,
    extra: Extra,
    head: Option<u64>,
    about: u64,
    with_account: &HashSet<u64>,
) -> Vec<Turn> {
    let mut turns: Vec<Turn> = managers
        .into_iter()
        .map(|(approver_id, standing_in_for)| Turn {
            approver_id,
            standing_in_for,
            pool: None,
        })
        .collect();
    let head = head
        .filter(|_| extra.department_head)
        .filter(|head| *head != about && turns.iter().all(|turn| turn.approver_id != Some(*head)));
    if let Some(head) = head {
        turns.push(Turn {
            approver_id: with_account.contains(&head).then_some(head),
            ..Turn::default()
        });
    }
    if extra.hr {
        turns.push(Turn {
            pool: Some(Pool::Hr),
            ..Turn::default()
        });
    }
    let for_hr = |turn: &Turn| turn.approver_id.is_none() && turn.pool != Some(Pool::Finance);
    turns.dedup_by(|one, before| for_hr(one) && for_hr(before));
    if extra.finance {
        turns.push(Turn {
            pool: Some(Pool::Finance),
            ..Turn::default()
        });
    }

    turns
}

/// The approver whose turn it is, the manager they stand in for, whoever stands in today for either
/// (`stands_for` holds those managers), Finance on its turn, or HR of that kind. Never one's own
/// request.
pub fn may_decide(actor: &Actor, request: &Request, stands_for: &[u64]) -> bool {
    let Some(turn) = request.current() else {
        return false;
    };
    if actor.sub == request.requested_by_sub || actor.employee_id == Some(request.employee_id) {
        return false;
    }
    let mut theirs = [turn.approver_id, turn.standing_in_for].into_iter().flatten();

    actor.manages.contains(&request.subject)
        || actor.finance && turn.pool == Some(Pool::Finance)
        || theirs.any(|one| actor.employee_id == Some(one) || stands_for.contains(&one))
}
