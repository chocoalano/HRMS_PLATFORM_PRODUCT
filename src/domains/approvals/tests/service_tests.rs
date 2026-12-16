//! Who is asked to approve, and who may answer. No database: these are rules.

use std::collections::HashSet;

use laravel::time::Timestamp;

use crate::domains::approvals::{Actor, Request, State, Step, Subject, Terms, due, half_gone, may_decide, plan};
use crate::domains::organization::{Route, RouteStep};

fn route(approvers: &[(u64, Option<u64>)]) -> Route {
    Route {
        steps: approvers
            .iter()
            .map(|&(employee_id, standing_in_for)| RouteStep {
                employee_id,
                standing_in_for,
            })
            .collect(),
        problems: Vec::new(),
    }
}

fn accounts(ids: &[u64]) -> HashSet<u64> {
    ids.iter().copied().collect()
}

#[test]
fn asks_as_many_levels_as_the_rule_says_in_the_order_of_the_route() {
    let route = route(&[(2, None), (3, Some(9))]);

    assert_eq!(plan(&route, &accounts(&[2, 3]), 1), vec![(Some(2), None)]);
    assert_eq!(
        plan(&route, &accounts(&[2, 3]), 2),
        vec![(Some(2), None), (Some(3), Some(9))]
    );
}

#[test]
fn hands_the_request_to_hr_when_nobody_on_the_route_can_answer() {
    // No manager at all, and a manager who has no account.
    assert_eq!(plan(&route(&[]), &accounts(&[]), 2), vec![(None, None)]);
    assert_eq!(plan(&route(&[(2, None)]), &accounts(&[]), 1), vec![(None, None)]);
    // Two levels without an account are one turn for HR, not two.
    assert_eq!(
        plan(&route(&[(2, None), (3, None)]), &accounts(&[]), 2),
        vec![(None, None)]
    );
    assert_eq!(
        plan(&route(&[(2, None), (3, None)]), &accounts(&[3]), 2),
        vec![(None, None), (Some(3), None)]
    );
}

fn step(level: u8, approver_id: Option<u64>, approved: Option<bool>) -> Step {
    Step {
        level,
        approver_id,
        standing_in_for: None,
        pool: None,
        approved,
        decided_by_sub: None,
        decided_at: None,
        note: None,
        due_at: None,
        reminded_at: None,
        overdue_at: None,
    }
}

fn request(steps: Vec<Step>, state: State) -> Request {
    Request {
        id: 1,
        subject: Subject::Leave,
        subject_id: 1,
        employee_id: 5,
        requested_by_sub: "sub-asker".to_owned(),
        title: String::new(),
        detail: String::new(),
        evidence_url: None,
        checks: Vec::new(),
        adjustable: None,
        state,
        terms: Terms::default(),
        steps,
        created_at: Timestamp::UNIX_EPOCH,
    }
}

fn actor(employee_id: Option<u64>, sub: &str, manages: &[Subject]) -> Actor {
    Actor {
        employee_id,
        sub: sub.to_owned(),
        manages: manages.to_vec(),
        finance: false,
    }
}

#[test]
fn only_the_approver_whose_turn_it_is_or_hr_of_that_kind_may_answer() {
    let waiting = request(
        vec![step(1, Some(2), Some(true)), step(2, Some(3), None)],
        State::Pending,
    );

    assert!(may_decide(&actor(Some(3), "sub-second", &[]), &waiting, &[]));
    assert!(
        !may_decide(&actor(Some(2), "sub-first", &[]), &waiting, &[]),
        "has answered"
    );
    assert!(may_decide(&actor(None, "sub-hr", &[Subject::Leave]), &waiting, &[]));
    assert!(!may_decide(&actor(None, "sub-hr", &[Subject::Overtime]), &waiting, &[]));
}

#[test]
fn nobody_answers_their_own_request() {
    let waiting = request(vec![step(1, Some(5), None)], State::Pending);

    // The subject of the request, even as its approver or as HR, and whoever typed it in.
    assert!(!may_decide(
        &actor(Some(5), "sub-self", &[Subject::Leave]),
        &waiting,
        &[]
    ));
    assert!(!may_decide(
        &actor(Some(9), "sub-asker", &[Subject::Leave]),
        &waiting,
        &[]
    ));
}

#[test]
fn a_settled_request_takes_no_more_answers() {
    for state in [State::Approved, State::Rejected, State::Cancelled] {
        let settled = request(vec![step(1, Some(3), None)], state);

        assert!(!may_decide(
            &actor(Some(3), "sub-second", &[Subject::Leave]),
            &settled,
            &[]
        ));
    }
}

#[test]
fn a_turn_is_late_after_its_hours_and_reminded_at_half() {
    let start = Timestamp::UNIX_EPOCH;
    let at = |seconds: i64| Timestamp::from_second(seconds).unwrap();

    assert_eq!(due(start, None).unwrap(), None, "no limit");
    let late = due(start, Some(2)).unwrap().unwrap();
    assert_eq!(late, at(7200));
    assert!(!half_gone(at(3599), late, 2).unwrap());
    assert!(half_gone(at(3600), late, 2).unwrap());
}

#[test]
fn reimbursement_cash_advances_requisitions_and_offers_are_kinds_of_request_too() {
    assert_eq!(Subject::parse("reimbursement"), Some(Subject::Reimbursement));
    assert_eq!(Subject::parse("cash_advance"), Some(Subject::CashAdvance));
    assert_eq!(Subject::parse("requisition"), Some(Subject::Requisition));
    assert_eq!(Subject::parse("offer"), Some(Subject::Offer));
    assert_eq!(Subject::ALL.len(), 6);
    // Pay above a requisition's budget is answered by the rule requisitions have.
    assert_eq!(Subject::Offer.ruled_by(), Subject::Requisition);
    assert_eq!(Subject::Leave.ruled_by(), Subject::Leave);
    for subject in Subject::ALL {
        assert_eq!(Subject::parse(subject.as_str()), Some(subject));
    }
}
