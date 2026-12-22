//! Who reports to whom on a given day: never in a circle, and who would approve.

use laravel::time::civil::{Date, date};

use crate::domains::organization::{
    Approval, Delegation, LineKind, Person, ReportingLine, RouteProblem, RouteStep, manager_on, route, would_cycle,
};

fn line(id: u64, employee: u64, manager: Option<u64>, from: Date, to: Option<Date>) -> ReportingLine {
    ReportingLine {
        id,
        employee_id: employee,
        manager_id: manager,
        kind: LineKind::Primary,
        effective_from: from,
        effective_to: to,
        reason: "Penempatan".to_owned(),
        recorded_by_sub: "sub".to_owned(),
        approval: Approval::Approved,
        prorate: false,
    }
}

fn person(id: u64) -> Person {
    Person {
        id,
        number: format!("E-{id}"),
        name: format!("Orang {id}"),
        department: None,
        position: None,
        branch: None,
        branch_id: None,
        user_id: Some(id + 100),
        suspended: false,
        has_left: false,
        incoming: false,
        joined_on: None,
        left_on: None,
        employment_type: None,
    }
}

fn step(employee_id: u64) -> RouteStep {
    RouteStep {
        employee_id,
        standing_in_for: None,
    }
}

const JAN: Date = date(2027, 1, 1);
const MAR: Date = date(2027, 3, 1);
const JUN: Date = date(2027, 6, 1);

#[test]
fn the_manager_is_the_one_of_the_day() {
    let lines = [
        line(1, 1, Some(2), JAN, Some(date(2027, 2, 28))),
        line(2, 1, Some(3), MAR, None),
    ];

    assert_eq!(manager_on(&lines, 1, date(2026, 12, 31)), None);
    assert_eq!(manager_on(&lines, 1, date(2027, 2, 28)), Some(2));
    assert_eq!(manager_on(&lines, 1, MAR), Some(3));
}

#[test]
fn a_line_that_is_not_approved_reports_to_nobody() {
    let mut waiting = line(1, 1, Some(2), JAN, None);
    waiting.approval = Approval::Pending;

    assert_eq!(manager_on(&[waiting], 1, MAR), None);
}

#[test]
fn a_circle_is_found_whether_it_is_direct_far_or_only_later() {
    // 2 reports to 1 now; from June, 3 reports to 1 as well and 4 to 3.
    let lines = [
        line(1, 2, Some(1), JAN, None),
        line(2, 3, Some(1), JUN, None),
        line(3, 4, Some(3), JAN, None),
    ];

    assert!(would_cycle(&lines, 1, 1, MAR), "yourself");
    assert!(would_cycle(&lines, 1, 2, MAR), "your own report");
    assert!(would_cycle(&lines, 1, 4, MAR), "a circle that only closes in June");
    assert!(!would_cycle(&lines, 2, 4, MAR));
}

#[test]
fn a_circle_after_the_new_line_ends_is_none() {
    // Employee 1's next manager is set from June, so a new line only holds until then, and 2 moves
    // under 1 only afterwards.
    let lines = [line(1, 1, Some(9), JUN, None), line(2, 2, Some(1), JUN, None)];

    assert!(!would_cycle(&lines, 1, 2, MAR));
}

#[test]
fn a_route_goes_two_managers_up() {
    let lines = [
        line(1, 1, Some(2), JAN, None),
        line(2, 2, Some(3), JAN, None),
        line(3, 3, Some(4), JAN, None),
    ];
    let people: Vec<Person> = (1..=4).map(person).collect();

    let found = route(&lines, &[], &people, 1, MAR);

    assert_eq!(found.steps, [step(2), step(3)]);
    assert!(found.problems.is_empty());
}

#[test]
fn a_delegate_stands_in_only_while_the_delegation_holds() {
    let lines = [line(1, 1, Some(2), JAN, None)];
    let people: Vec<Person> = (1..=3).map(person).collect();
    let away = Delegation {
        id: 1,
        manager_id: 2,
        delegate_id: 3,
        starts_on: MAR,
        ends_on: date(2027, 3, 14),
        reason: "Cuti".to_owned(),
        revoked: false,
    };

    let during = route(&lines, std::slice::from_ref(&away), &people, 1, date(2027, 3, 14));
    let after = route(&lines, std::slice::from_ref(&away), &people, 1, date(2027, 3, 15));
    let revoked = Delegation { revoked: true, ..away };

    assert_eq!(
        during.steps,
        [RouteStep {
            employee_id: 3,
            standing_in_for: Some(2)
        }]
    );
    assert_eq!(after.steps, [step(2)]);
    assert_eq!(route(&lines, &[revoked], &people, 1, MAR).steps, [step(2)]);
}

#[test]
fn a_route_says_what_is_wrong_with_it() {
    let people: Vec<Person> = (1..=3).map(person).collect();
    assert_eq!(route(&[], &[], &people, 1, MAR).problems, [RouteProblem::NoManager]);

    let lines = [line(1, 1, Some(2), JAN, None)];
    let mut gone = people.clone();
    gone[1].has_left = true;
    assert_eq!(route(&lines, &[], &gone, 1, MAR).problems, [RouteProblem::ManagerLeft]);

    let mut unlinked = people.clone();
    unlinked[1].user_id = None;
    let found = route(&lines, &[], &unlinked, 1, MAR);
    assert_eq!(found.problems, [RouteProblem::NoAccount]);
    assert_eq!(found.steps, [step(2)]);

    let circle = [line(1, 1, Some(2), JAN, None), line(2, 2, Some(1), JAN, None)];
    assert_eq!(route(&circle, &[], &people, 1, MAR).problems, [RouteProblem::Cycle]);
}
