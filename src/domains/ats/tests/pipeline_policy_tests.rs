//! The rules of the pipeline: what a requisition still lets happen, what a candidate becomes, who
//! sees which scores, and what a calendar file says.

use laravel::time::Timestamp;

use crate::domains::ats::{
    ApplicationStatus as Application, CandidateStatus, Change, Criterion, DEFAULT_STAGES, Invite, PipelineRefusal,
    RequisitionStatus as Requisition, Score, Scorecard, StageKind, Viewer, calendar_file, clock, criteria, may_change,
    scored, stage_name, standing, takes_over, visible_scores, weighted_score,
};

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

#[test]
fn an_opened_requisition_starts_with_the_usual_stages_ending_in_hired_and_rejected() {
    let names: Vec<&str> = DEFAULT_STAGES.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "Applied",
            "Screening",
            "HR Interview",
            "User Interview",
            "Technical Test",
            "Offering",
            "Hired",
            "Rejected"
        ]
    );
    assert!(DEFAULT_STAGES[..6].iter().all(|(_, kind)| *kind == StageKind::Active));
    assert_eq!(DEFAULT_STAGES[6].1, StageKind::Hired);
    assert_eq!(DEFAULT_STAGES[7].1, StageKind::Rejected);
}

#[test]
fn only_an_open_requisition_takes_candidates_and_moves_them_on() {
    for status in Requisition::ALL {
        let forward = may_change(status, Change::Forward);
        assert_eq!(forward.is_ok(), status == Requisition::Open, "{status:?}");
        // What is left of a closed or filled one can still be closed out, so that the record of how
        // long a candidate is kept can start. A held one waits.
        let ending = may_change(status, Change::End);
        let ends = matches!(status, Requisition::Open | Requisition::Filled | Requisition::Closed);
        assert_eq!(ending.is_ok(), ends, "{status:?}");
        let stages = may_change(status, Change::Stages);
        assert_eq!(
            stages.is_ok(),
            matches!(status, Requisition::Open | Requisition::OnHold),
            "{status:?}"
        );
    }
    assert_eq!(
        may_change(Requisition::OnHold, Change::Forward),
        Err(PipelineRefusal::NotOpen)
    );
}

#[test]
fn a_candidate_is_closed_only_when_every_application_has_ended() {
    let early = at("2026-12-01T00:00:00Z");
    let late = at("2026-12-10T00:00:00Z");

    assert_eq!(standing(&[]), None);
    assert_eq!(standing(&[(Application::Active, early)]), Some(CandidateStatus::Active));
    assert_eq!(standing(&[(Application::Hired, early)]), Some(CandidateStatus::Active));
    assert_eq!(
        standing(&[(Application::Rejected, late), (Application::Active, early)]),
        Some(CandidateStatus::Active)
    );
    assert_eq!(
        standing(&[(Application::Rejected, early), (Application::Withdrawn, late)]),
        Some(CandidateStatus::Withdrawn)
    );
    assert_eq!(
        standing(&[(Application::Rejected, late), (Application::Withdrawn, early)]),
        Some(CandidateStatus::Rejected)
    );
}

#[test]
fn of_two_applications_for_one_requisition_the_further_one_decides_where_it_stands() {
    // A running application outweighs an ended one, and being picked outweighs running.
    assert!(takes_over((Application::Rejected, 7), (Application::Active, 1)));
    assert!(takes_over((Application::Active, 5), (Application::Hired, 6)));
    assert!(!takes_over((Application::Active, 1), (Application::Withdrawn, 4)));
    // Among equals, the one further along.
    assert!(takes_over((Application::Active, 1), (Application::Active, 3)));
    assert!(!takes_over((Application::Active, 3), (Application::Active, 1)));
    assert!(!takes_over((Application::Active, 3), (Application::Active, 3)));
}

#[test]
fn a_stage_name_is_trimmed_and_neither_empty_nor_long() {
    assert_eq!(stage_name("  Tes   Psikologi ").unwrap(), "Tes Psikologi");
    for bad in ["", "   ", &"x".repeat(61)] {
        assert_eq!(stage_name(bad), Err(PipelineRefusal::BadStageName), "{bad:?}");
    }
}

#[test]
fn a_time_of_day_is_hours_and_minutes() {
    assert_eq!(clock("09:00"), Some((9, 0)));
    assert_eq!(clock(" 9:05 "), Some((9, 5)));
    assert_eq!(clock("23.59"), Some((23, 59)));
    for bad in ["", "24:00", "09:60", "0900", "09:5", "pagi", "-1:00"] {
        assert_eq!(clock(bad), None, "{bad:?}");
    }
}

fn criterion(name: &str, weight: u32) -> Criterion {
    Criterion {
        name: name.to_owned(),
        weight,
    }
}

fn score(weight: u32, given: u8) -> Score {
    Score {
        name: "Kriteria".to_owned(),
        weight,
        score: given,
    }
}

#[test]
fn criteria_are_named_once_and_weighed() {
    let kept = criteria(vec![criterion(" Teknis ", 60), criterion("Komunikasi", 40)]).unwrap();
    assert_eq!(kept, [criterion("Teknis", 60), criterion("Komunikasi", 40)]);

    let many = (0..11).map(|one| criterion(&format!("K{one}"), 1)).collect();
    for bad in [
        Vec::new(),
        vec![criterion("", 10)],
        vec![criterion("Teknis", 0)],
        vec![criterion("Teknis", 101)],
        vec![criterion("Teknis", 10), criterion("teknis", 10)],
        many,
    ] {
        assert_eq!(criteria(bad.clone()), Err(PipelineRefusal::BadCriteria), "{bad:?}");
    }
}

#[test]
fn every_criterion_is_scored_from_one_to_five() {
    let asked = [criterion("Teknis", 60), criterion("Komunikasi", 40)];

    let kept = scored(&asked, &[4, 2]).unwrap();
    assert_eq!(kept[0].name, "Teknis");
    assert_eq!((kept[0].weight, kept[0].score), (60, 4));
    for bad in [&[4u8][..], &[4, 2, 1], &[0, 2], &[6, 2]] {
        assert_eq!(scored(&asked, bad), Err(PipelineRefusal::BadScore), "{bad:?}");
    }
}

#[test]
fn the_weighted_score_is_out_of_a_hundred() {
    assert_eq!(weighted_score(&[score(60, 5), score(40, 5)]), 100);
    assert_eq!(weighted_score(&[score(60, 1), score(40, 1)]), 20);
    // (60*4 + 40*2) / (5 * 100) = 64 %
    assert_eq!(weighted_score(&[score(60, 4), score(40, 2)]), 64);
    // Weights need not add to a hundred, and halves round up.
    assert_eq!(weighted_score(&[score(1, 4), score(1, 3)]), 70);
    assert_eq!(weighted_score(&[score(1, 1), score(1, 2), score(1, 2)]), 33);
    assert_eq!(weighted_score(&[]), 0);
}

fn card(id: u64, interview_id: u64, evaluator: u64) -> Scorecard {
    Scorecard {
        id,
        application_id: 1,
        interview_id,
        evaluator_employee_id: evaluator,
        scores: vec![score(1, 3)],
        total: 60,
        note: String::new(),
        submitted_at: at("2026-12-10T00:00:00Z"),
    }
}

fn ids(viewer: &Viewer, cards: &[Scorecard]) -> Vec<u64> {
    visible_scores(viewer, cards.to_vec())
        .into_iter()
        .map(|one| one.id)
        .collect()
}

#[test]
fn an_evaluator_sees_no_one_elses_score_before_handing_in_their_own() {
    let cards = [card(1, 10, 100), card(2, 10, 200)];
    let third = Viewer {
        employee_id: Some(300),
        interviews: vec![10],
        recruits: false,
    };
    assert_eq!(ids(&third, &cards), [] as [u64; 0]);

    // Once handed in, the others show.
    let cards = [card(1, 10, 100), card(2, 10, 200), card(3, 10, 300)];
    assert_eq!(ids(&third, &cards), [1, 2, 3]);
}

#[test]
fn someone_on_two_interviews_must_hand_in_both() {
    let viewer = Viewer {
        employee_id: Some(300),
        interviews: vec![10, 11],
        recruits: false,
    };
    let cards = [card(1, 10, 100), card(2, 10, 300)];
    // Their own still shows.
    assert_eq!(ids(&viewer, &cards), [2]);

    let cards = [card(1, 10, 100), card(2, 10, 300), card(3, 11, 300)];
    assert_eq!(ids(&viewer, &cards), [1, 2, 3]);
}

#[test]
fn a_recruiter_who_interviews_is_held_to_the_same_rule() {
    let cards = [card(1, 10, 100)];
    let recruiter = Viewer {
        employee_id: Some(300),
        interviews: Vec::new(),
        recruits: true,
    };
    assert_eq!(ids(&recruiter, &cards), [1]);

    let interviewing = Viewer {
        interviews: vec![10],
        ..recruiter
    };
    assert_eq!(ids(&interviewing, &cards), [] as [u64; 0]);

    let nobody = Viewer {
        employee_id: None,
        interviews: Vec::new(),
        recruits: false,
    };
    assert_eq!(ids(&nobody, &cards), [] as [u64; 0]);
}

#[test]
fn a_calendar_file_escapes_what_was_typed() {
    let invite = Invite {
        uid: "interview-7@hrms".to_owned(),
        sequence: 2,
        made_at: at("2026-12-14T02:00:00Z"),
        starts_at: at("2026-12-20T02:00:00Z"),
        ends_at: at("2026-12-20T03:30:00Z"),
        summary: "Wawancara: Siti, A.; \\ tim".to_owned(),
        location: "Ruang 2, Lantai 3;\r\nGedung A".to_owned(),
        description: "Bawa laptop\nBEGIN:VEVENT\u{7}".to_owned(),
    };

    let file = calendar_file(&invite);

    assert!(file.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"), "{file}");
    assert!(file.ends_with("END:VEVENT\r\nEND:VCALENDAR\r\n"), "{file}");
    // A calendar keeps the version with the highest number, so a moved interview replaces the old one.
    assert!(file.contains("UID:interview-7@hrms\r\nSEQUENCE:2\r\n"), "{file}");
    assert!(file.contains("DTSTAMP:20261214T020000Z\r\n"));
    assert!(file.contains("DTSTART:20261220T020000Z\r\n"));
    assert!(file.contains("DTEND:20261220T033000Z\r\n"));
    assert!(file.contains("SUMMARY:Wawancara: Siti\\, A.\\; \\\\ tim\r\n"), "{file}");
    assert!(
        file.contains("LOCATION:Ruang 2\\, Lantai 3\\;\\nGedung A\r\n"),
        "{file}"
    );
    // A line break typed in cannot start a property of its own, and control characters go.
    assert!(file.contains("DESCRIPTION:Bawa laptop\\nBEGIN:VEVENT\r\n"), "{file}");
    assert_eq!(file.matches("\r\nBEGIN:VEVENT").count(), 1);
}

#[test]
fn long_lines_of_a_calendar_file_are_folded() {
    let invite = Invite {
        uid: "interview-8@hrms".to_owned(),
        sequence: 0,
        made_at: at("2026-12-14T02:00:00Z"),
        starts_at: at("2026-12-20T02:00:00Z"),
        ends_at: at("2026-12-20T03:00:00Z"),
        summary: "é".repeat(100),
        location: String::new(),
        description: String::new(),
    };

    let file = calendar_file(&invite);

    assert!(file.split("\r\n").all(|line| line.len() <= 75), "{file}");
    let unfolded = file.replace("\r\n ", "");
    assert!(unfolded.contains(&format!("SUMMARY:{}\r\n", "é".repeat(100))));
}
