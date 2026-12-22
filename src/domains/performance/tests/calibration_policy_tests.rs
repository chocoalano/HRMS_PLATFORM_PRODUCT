//! The rules of calibration and the nine boxes.

use crate::domains::performance::{
    CalibrationRefusal, CommitteeMember, CompetencyResult, Decimal, Group, Level, ResultSheet, ShownGroup, policies,
};

fn score(text: &str) -> Decimal {
    Decimal::parse(text).expect("a number")
}

#[test]
fn a_score_falls_in_the_band_it_rounds_to() {
    for (given, band) in [
        ("1", Level::Low),
        ("2.4999", Level::Low),
        ("2.5", Level::Medium),
        ("3.4999", Level::Medium),
        ("3.5", Level::High),
        ("5", Level::High),
    ] {
        assert_eq!(policies::performance_band(score(given)), band, "{given}");
    }
}

#[test]
fn the_nine_boxes_go_across_by_performance_and_up_by_potential() {
    let mut seen = Vec::new();
    for potential in [Level::Low, Level::Medium, Level::High] {
        for given in ["2", "3", "4"] {
            seen.push(policies::nine_box(Some(score(given)), Some(potential)).expect("a box"));
        }
    }
    assert_eq!(seen, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(policies::nine_box(None, Some(Level::High)), None);
    assert_eq!(policies::nine_box(Some(score("3")), None), None);
}

#[test]
fn a_member_covers_the_departments_named_or_all() {
    let mut member = CommitteeMember {
        cycle_id: 1,
        employee_id: 2,
        member_sub: "sub".to_owned(),
        departments: None,
    };
    assert!(policies::covers(&member, None));
    assert!(policies::covers(&member, Some("Operasional")));

    member.departments = Some(vec!["Operasional".to_owned()]);
    assert!(policies::covers(&member, Some("operasional")));
    assert!(!policies::covers(&member, Some("Keuangan")));
    assert!(
        !policies::covers(&member, None),
        "no department is only for those who cover all"
    );
}

#[test]
fn a_change_says_why_and_stays_on_the_scale() {
    let check = |value: Option<&str>, reason: &str| policies::validate_calibration(value.map(score), reason);

    assert_eq!(check(Some("3"), "  "), Err(CalibrationRefusal::NoReason));
    assert_eq!(
        check(Some("3"), &"a".repeat(1_001)),
        Err(CalibrationRefusal::LongReason)
    );
    assert_eq!(check(Some("0.9999"), "x"), Err(CalibrationRefusal::BadScore));
    assert_eq!(check(Some("5.0001"), "x"), Err(CalibrationRefusal::BadScore));
    for fine in [Some("1"), Some("5"), Some("3.25"), None] {
        assert_eq!(check(fine, "Disepakati"), Ok(()), "{fine:?}");
    }
}

#[test]
fn a_kept_sheet_reads_back_as_it_was_written() {
    let sheet = ResultSheet {
        groups: vec![ShownGroup {
            group: Group::Colleagues,
            weight: 40,
            responses: 5,
            score: Some(score("2.8")),
        }],
        competencies: vec![CompetencyResult {
            competency_id: 1,
            name: "Komunikasi".to_owned(),
            groups: vec![(Group::Own, score("4"))],
            score: None,
            comments: vec![(Group::Manager, "Baik".to_owned())],
        }],
        summaries: vec![(Group::Own, "Catatan".to_owned())],
    };
    let written = serde_json::to_string(&sheet).expect("written");

    assert_eq!(serde_json::from_str::<ResultSheet>(&written).expect("read"), sheet);
}
