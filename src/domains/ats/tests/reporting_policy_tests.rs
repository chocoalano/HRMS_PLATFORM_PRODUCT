//! The counting of the recruitment reports, and what may be written down of a publication or a cost.

use std::collections::{HashMap, HashSet};

use laravel::time::civil::Date;

use crate::domains::ats::report::{self, Entered, Offered, Step, TaskFact, Visit};
use crate::domains::ats::{
    ApplicationStatus, CandidateSource, OfferStatus, Readiness, SourcingRefusal, StageKind, TaskGroup, TaskKind,
    TaskStatus, channel_link, channel_name, source_cost,
};

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn entered(id: u64, stage_id: u64, status: ApplicationStatus) -> Entered {
    Entered {
        id,
        requisition_id: 1,
        candidate_id: id,
        status,
        stage_id,
        applied_on: day("2027-01-01"),
        changed_on: day("2027-01-05"),
    }
}

fn step(id: u64, name: &str, position: u32, kind: StageKind) -> Step {
    Step {
        id,
        name: name.to_owned(),
        position,
        kind,
    }
}

fn visit(application_id: u64, stage_id: u64, name: &str) -> Visit {
    Visit {
        application_id,
        stage_id,
        stage_name: name.to_owned(),
    }
}

#[test]
fn a_funnel_says_where_applications_ended() {
    let stages = [
        step(1, "Applied", 1, StageKind::Active),
        step(2, "Screening", 2, StageKind::Active),
        step(3, "Rejected", 3, StageKind::Rejected),
    ];
    let applications = [
        entered(1, 3, ApplicationStatus::Rejected),
        entered(2, 2, ApplicationStatus::Active),
        entered(3, 1, ApplicationStatus::Withdrawn),
    ];
    let visits = [
        visit(1, 1, "Applied"),
        visit(1, 2, "Screening"),
        visit(1, 3, "Rejected"),
        visit(2, 1, "Applied"),
        visit(2, 2, "Screening"),
        // Put back and forward again: still one application that reached it.
        visit(2, 1, "Applied"),
        visit(2, 2, "Screening"),
        visit(3, 1, "Applied"),
    ];

    let funnel = report::funnel(&applications, &stages, &visits);

    let lines: Vec<(&str, usize, usize, usize, u32)> = funnel
        .iter()
        .map(|one| {
            (
                one.name.as_str(),
                one.reached,
                one.rejected,
                one.withdrawn,
                one.drop_off,
            )
        })
        .collect();
    assert_eq!(lines, [("Applied", 3, 0, 1, 33), ("Screening", 2, 1, 0, 50)]);
}

#[test]
fn a_source_is_costed_per_person_taken_on() {
    let applications = [
        entered(1, 1, ApplicationStatus::Hired),
        entered(2, 1, ApplicationStatus::Rejected),
    ];
    let sources = HashMap::from([(1, CandidateSource::JobBoard), (2, CandidateSource::JobBoard)]);
    let hired = HashSet::from([1]);
    let costs = [(CandidateSource::JobBoard, 900_000), (CandidateSource::Agency, 500_000)];

    let lines = report::sources(&applications, &sources, &hired, &costs);

    let board = lines
        .iter()
        .find(|one| one.source == CandidateSource::JobBoard)
        .unwrap();
    assert_eq!((board.applications, board.hired, board.conversion), (2, 1, 50));
    assert_eq!((board.cost, board.cost_per_hire), (900_000, Some(900_000)));
    // Money spent with nobody taken on has no price per person.
    let agency = lines.iter().find(|one| one.source == CandidateSource::Agency).unwrap();
    assert_eq!(
        (agency.applications, agency.cost, agency.cost_per_hire),
        (0, 500_000, None)
    );
    assert_eq!(lines.len(), 2);
}

#[test]
fn acceptance_leaves_out_what_is_still_waiting_or_was_withdrawn() {
    let offers: Vec<Offered> = [
        OfferStatus::Accepted,
        OfferStatus::Declined,
        OfferStatus::Expired,
        OfferStatus::Sent,
        OfferStatus::Withdrawn,
    ]
    .into_iter()
    .map(|status| Offered {
        status,
        sent_on: day("2027-01-01"),
    })
    .collect();

    let counts = report::offer_counts(&offers);

    assert_eq!(
        (counts.sent, counts.accepted, counts.waiting, counts.withdrawn),
        (5, 1, 1, 1)
    );
    assert_eq!(counts.acceptance, 33);
}

#[test]
fn a_new_employee_is_ready_when_nothing_due_by_their_first_day_is_open() {
    let task = |conversion_id, status, due: &str| TaskFact {
        conversion_id,
        group: TaskGroup::It,
        kind: TaskKind::Laptop,
        status,
        due_on: day(due),
    };
    let tasks = [
        task(1, TaskStatus::Done, "2027-01-04"),
        task(1, TaskStatus::Open, "2027-02-01"),
        task(2, TaskStatus::Open, "2027-01-04"),
    ];
    let starting = [(1, day("2027-01-04")), (2, day("2027-01-04"))];

    let first = report::first_day(&starting, &tasks, |conversion, kind| match (conversion, kind) {
        (1, TaskKind::Laptop) => Readiness::Done,
        (2, TaskKind::Laptop) => Readiness::Late,
        _ => Readiness::Missing,
    });

    assert_eq!((first.hires, first.ready), (2, 1));
    let laptop = first.items.iter().find(|one| one.kind == TaskKind::Laptop).unwrap();
    assert_eq!((laptop.done, laptop.open, laptop.late, laptop.missing), (1, 0, 1, 0));
    let late = report::late_tasks(&tasks, day("2027-01-05"));
    assert_eq!((late.len(), late[0].open, late[0].late), (1, 2, 1));
}

#[test]
fn a_published_link_can_only_open_a_web_page() {
    assert_eq!(channel_name("  Job   Street ").unwrap(), "Job Street");
    assert_eq!(channel_name("   "), Err(SourcingRefusal::BadChannel));
    assert_eq!(channel_link(None), Ok(None));
    assert_eq!(channel_link(Some("  ")), Ok(None));
    assert_eq!(
        channel_link(Some("https://karier.contoh.com/1")),
        Ok(Some("https://karier.contoh.com/1".to_owned()))
    );
    for bad in [
        "javascript:alert(1)",
        "data:text/html,a",
        "//contoh.com",
        "https://",
        "https://contoh.com/a b",
    ] {
        assert_eq!(channel_link(Some(bad)), Err(SourcingRefusal::BadLink), "{bad}");
    }
}

#[test]
fn a_cost_is_some_rupiah_on_a_day_that_has_come() {
    let today = day("2027-01-10");

    assert_eq!(source_cost(1, today, "  Iklan ", today), Ok("Iklan".to_owned()));
    assert_eq!(source_cost(0, today, "", today), Err(SourcingRefusal::BadAmount));
    assert_eq!(source_cost(-5, today, "", today), Err(SourcingRefusal::BadAmount));
    assert_eq!(
        source_cost(1, day("2027-01-11"), "", today),
        Err(SourcingRefusal::BadDate)
    );
    assert_eq!(
        source_cost(1, today, &"a".repeat(201), today),
        Err(SourcingRefusal::BadNote)
    );
}
