//! The pure rules: formulas and their vectors, weights, the order of a cycle, who takes part, who
//! may see and answer, when to remind, and which competencies apply.

use laravel::time::civil::Date;

use crate::domains::organization::Person;
use crate::domains::performance::policies;
use crate::domains::performance::{
    Cadence, CompetencyTarget, CycleCompetency, CycleRefusal, CycleSettings, CycleStatus, Decimal, Direction,
    GoalRefusal, Participant, ParticipantScope, PlanState, Viewer,
};

fn number(text: &str) -> Decimal {
    Decimal::parse(text).unwrap_or_else(|| panic!("not a number: {text}"))
}

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn achieved(direction: Direction, target: &str, actual: &str) -> String {
    policies::kpi_achievement(direction, number(target), number(actual), Decimal::whole(120)).to_string()
}

#[test]
fn numbers_are_read_with_a_comma_or_a_point_and_kept_exact() {
    assert_eq!(number("80").to_string(), "80");
    assert_eq!(number("99,5").to_string(), "99.5");
    assert_eq!(number(" 0.0001 ").to_string(), "0.0001");
    assert_eq!(number("5000000000").to_string(), "5000000000");
    for bad in ["", "-1", "1.00001", "abc", "1.2.3", "99999999999999999", "1e5", "."] {
        assert_eq!(Decimal::parse(bad), None, "{bad}");
    }
}

#[test]
fn maximize_is_actual_over_target_up_to_the_cap() {
    assert_eq!(achieved(Direction::Maximize, "100", "80"), "80");
    assert_eq!(achieved(Direction::Maximize, "100", "150"), "120");
    assert_eq!(achieved(Direction::Maximize, "100", "0"), "0");
    assert_eq!(achieved(Direction::Maximize, "3", "1"), "33.3333");
}

#[test]
fn minimize_is_target_over_actual_and_nothing_at_all_is_the_cap() {
    // 125% is cut to the cap.
    assert_eq!(achieved(Direction::Minimize, "5", "4"), "120");
    assert_eq!(achieved(Direction::Minimize, "5", "10"), "50");
    assert_eq!(achieved(Direction::Minimize, "5", "0"), "120");
}

#[test]
fn binary_is_all_or_nothing() {
    assert_eq!(achieved(Direction::Binary, "1", "1"), "100");
    assert_eq!(achieved(Direction::Binary, "1", "0"), "0");
}

#[test]
fn what_was_never_recorded_counts_as_nothing_even_when_less_is_better() {
    let cap = Decimal::whole(120);
    let unrecorded = policies::measure_achievement(Direction::Minimize, number("5"), None, cap);
    assert_eq!(unrecorded, Decimal::ZERO);
}

#[test]
fn a_target_of_zero_is_refused() {
    for direction in [Direction::Maximize, Direction::Minimize] {
        assert_eq!(
            policies::validate_target(direction, Decimal::ZERO),
            Err(GoalRefusal::BadTarget)
        );
        assert_eq!(policies::validate_target(direction, number("0.5")), Ok(()));
    }
    // A yes-or-no measure has no target to speak of.
    assert_eq!(policies::validate_target(Direction::Binary, Decimal::ZERO), Ok(()));
}

#[test]
fn weights_add_up_to_exactly_a_hundred() {
    assert_eq!(policies::total_weight(&[60, 40]), Ok(()));
    assert_eq!(policies::total_weight(&[60, 39]), Err(GoalRefusal::WeightNot100(99)));
    assert_eq!(policies::total_weight(&[60, 41]), Err(GoalRefusal::WeightNot100(101)));
    assert_eq!(policies::total_weight(&[]), Err(GoalRefusal::Empty));
}

#[test]
fn the_score_is_the_weighted_average() {
    let score = policies::weighted_score(&[(60, number("80")), (40, number("120"))]);
    assert_eq!(score.to_string(), "96");
    assert_eq!(policies::weighted_score(&[]), Decimal::ZERO);
}

#[test]
fn a_score_maps_to_the_scale_from_one_to_the_cap() {
    let cap = Decimal::whole(120);
    let on = |achievement: &str| policies::scale_score(number(achievement), cap).to_string();
    assert_eq!(on("0"), "1");
    assert_eq!(on("60"), "3");
    assert_eq!(on("120"), "5");
    assert_eq!(on("500"), "5");
}

#[test]
fn a_cycle_only_moves_one_step_forward() {
    use CycleStatus::{Calibration, Closed, Draft, GoalSetting, InProgress, Published, Review};

    let order = [Draft, GoalSetting, InProgress, Review, Calibration, Published, Closed];
    for (place, from) in order.iter().enumerate() {
        for (other, to) in order.iter().enumerate() {
            let expected = if other == place + 1 {
                Ok(())
            } else {
                Err(CycleRefusal::BadStatus)
            };
            assert_eq!(policies::next_status(*from, *to), expected, "{from:?} -> {to:?}");
        }
    }
}

#[test]
fn the_usual_settings_are_the_agreed_ones_and_are_valid() {
    let usual = CycleSettings::default();
    assert_eq!((usual.kpi_weight, usual.competency_weight), (70, 30));
    let relations = usual.relation_weights;
    assert_eq!(
        (
            relations.manager,
            relations.self_assessment,
            relations.peer,
            relations.subordinate
        ),
        (50, 10, 25, 15)
    );
    assert_eq!((usual.anonymity_threshold, usual.achievement_cap), (3, 120));
    assert_eq!(usual.scale_labels.len(), 5);
    assert_eq!(policies::validate_settings(&usual), Ok(()));
}

#[test]
fn settings_that_do_not_add_up_are_refused() {
    let with = |change: fn(&mut CycleSettings)| {
        let mut settings = CycleSettings::default();
        change(&mut settings);
        policies::validate_settings(&settings)
    };
    assert_eq!(with(|s| s.kpi_weight = 71), Err(CycleRefusal::BadWeights));
    assert_eq!(
        with(|s| s.relation_weights.peer = 24),
        Err(CycleRefusal::BadRelationWeights)
    );
    assert_eq!(with(|s| s.anonymity_threshold = 2), Err(CycleRefusal::BadThreshold));
    assert_eq!(with(|s| s.achievement_cap = 99), Err(CycleRefusal::BadCap));
    assert_eq!(
        with(|s| s.scale_labels[2] = "  ".to_owned()),
        Err(CycleRefusal::BadScale)
    );
    assert_eq!(with(|s| s.scale_labels.truncate(4)), Err(CycleRefusal::BadScale));
}

fn person(id: u64) -> Person {
    Person {
        id,
        number: format!("E-{id}"),
        name: format!("Orang {id}"),
        department: Some("Operasional".to_owned()),
        position: Some("Kasir".to_owned()),
        branch: Some("Jakarta".to_owned()),
        branch_id: None,
        user_id: Some(id),
        has_left: false,
        incoming: false,
        suspended: false,
        joined_on: Some(day("2025-01-01")),
        left_on: None,
        employment_type: None,
    }
}

#[test]
fn who_left_or_has_not_started_or_joined_too_late_does_not_take_part() {
    let cutoff = day("2026-06-30");
    let takes = |one: &Person| policies::eligible(one, cutoff, &ParticipantScope::All);

    assert!(takes(&person(1)));
    assert!(!takes(&Person {
        has_left: true,
        ..person(2)
    }));
    assert!(!takes(&Person {
        incoming: true,
        ..person(3)
    }));
    assert!(!takes(&Person {
        joined_on: Some(day("2026-07-01")),
        ..person(4)
    }));
    assert!(takes(&Person {
        joined_on: Some(cutoff),
        ..person(5)
    }));
    // Nothing says when they joined: kept, for HR to take out.
    assert!(takes(&Person {
        joined_on: None,
        ..person(6)
    }));
}

#[test]
fn a_scope_narrows_by_department_or_branch_without_regard_to_case() {
    let cutoff = day("2026-06-30");
    let departments = ParticipantScope::Departments(vec!["operasional".to_owned()]);
    let branches = ParticipantScope::Branches(vec!["Bandung".to_owned()]);

    assert!(policies::eligible(&person(1), cutoff, &departments));
    assert!(!policies::eligible(&person(1), cutoff, &branches));
    let elsewhere = Person {
        department: None,
        ..person(2)
    };
    assert!(!policies::eligible(&elsewhere, cutoff, &departments));
}

fn participant(employee_id: u64, manager: Option<u64>) -> Participant {
    Participant {
        id: 1,
        cycle_id: 1,
        employee_id,
        manager_employee_id: manager,
        department: None,
        position: None,
        branch: None,
        potential: None,
        potential_by_sub: None,
        asked_at_opening: false,
        plan: PlanState::default(),
    }
}

#[test]
fn only_the_manager_or_hr_answers_a_plan_and_never_ones_own() {
    let theirs = participant(2, Some(3));
    let viewer = |employee_id, manages| Viewer { employee_id, manages };

    assert!(policies::may_decide(&viewer(Some(3), false), &theirs).is_ok());
    assert!(policies::may_decide(&viewer(None, true), &theirs).is_ok());
    assert_eq!(
        policies::may_decide(&viewer(Some(2), true), &theirs),
        Err(GoalRefusal::OwnPlan)
    );
    assert_eq!(
        policies::may_decide(&viewer(Some(4), false), &theirs),
        Err(GoalRefusal::Unknown)
    );
    assert!(policies::may_see(&viewer(Some(2), false), &theirs));
    assert!(!policies::may_see(&viewer(Some(4), false), &theirs));
    assert!(policies::may_edit(&viewer(Some(2), false), &theirs));
    assert!(!policies::may_edit(&viewer(Some(3), false), &theirs));
    assert!(policies::may_edit(&viewer(None, true), &theirs));
}

#[test]
fn a_reminder_is_counted_by_whole_periods_of_the_cadence() {
    let since = day("2026-12-01");
    let at = |cadence, today: &str| policies::reminder_period(cadence, since, day(today));

    assert_eq!(at(Cadence::Weekly, "2026-12-01"), 0);
    assert_eq!(at(Cadence::Weekly, "2026-12-07"), 0);
    assert_eq!(at(Cadence::Weekly, "2026-12-08"), 1);
    assert_eq!(at(Cadence::Weekly, "2026-12-15"), 2);
    assert_eq!(at(Cadence::Biweekly, "2026-12-14"), 0);
    assert_eq!(at(Cadence::Biweekly, "2026-12-15"), 1);
    assert_eq!(at(Cadence::Monthly, "2026-12-30"), 0);
    assert_eq!(at(Cadence::Monthly, "2026-12-31"), 1);
    assert_eq!(at(Cadence::Weekly, "2026-11-01"), 0);
}

fn chosen(id: u64, target: CompetencyTarget, name: &str) -> CycleCompetency {
    CycleCompetency {
        competency_id: id,
        target,
        target_name: name.to_owned(),
        name: format!("Kompetensi {id}"),
        description: String::new(),
        levels: vec![String::new(); 5],
    }
}

#[test]
fn a_position_has_its_own_set_before_a_department_and_a_department_before_everyone() {
    let set = [
        chosen(1, CompetencyTarget::All, ""),
        chosen(2, CompetencyTarget::Department, "Operasional"),
        chosen(3, CompetencyTarget::Position, "Kasir"),
    ];
    let ids = |department: Option<&str>, position: Option<&str>| {
        policies::competencies_for(department, position, &set)
            .iter()
            .map(|one| one.competency_id)
            .collect::<Vec<_>>()
    };

    assert_eq!(ids(Some("operasional"), Some("kasir")), [3]);
    assert_eq!(ids(Some("Operasional"), Some("Gudang")), [2]);
    assert_eq!(ids(Some("Keuangan"), None), [1]);
}

#[test]
fn a_file_is_judged_by_how_it_begins() {
    let kind = |contents: &[u8]| policies::file_type(contents).map(|one| one.mime());
    assert_eq!(kind(b"%PDF-1.7 ..."), Some("application/pdf"));
    assert_eq!(kind(b"\x89PNG\r\n\x1a\n..."), Some("image/png"));
    assert_eq!(kind(b"\xff\xd8\xff\xe0..."), Some("image/jpeg"));
    assert_eq!(kind(b"MZ\x90\x00"), None);
    assert_eq!(kind(b""), None);
}
