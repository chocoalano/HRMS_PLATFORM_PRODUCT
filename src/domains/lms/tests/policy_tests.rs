//! The rules on their own: addresses, file names, the time a beat is worth and whom a rule takes in.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::lms::policies;
use crate::domains::lms::{
    Attempt, AttemptStatus, CourseRefusal, CourseSettings, Presented, QuestionContent, QuestionKind, QuestionRefusal,
    QuizItem, QuizRefusal, QuizSettings, RuleTarget,
};
use crate::domains::organization::Person;

fn person() -> Person {
    Person {
        id: 1,
        number: "E-1".to_owned(),
        name: "Budi".to_owned(),
        department: Some("Operasional".to_owned()),
        position: Some("Teknisi".to_owned()),
        branch: Some("Bandung".to_owned()),
        branch_id: None,
        user_id: None,
        has_left: false,
        incoming: false,
        suspended: false,
        joined_on: Some("2026-12-01".parse().unwrap()),
        left_on: None,
        employment_type: None,
    }
}

#[test]
fn only_web_addresses_are_linked() {
    assert_eq!(
        policies::link(" https://example.com/a?b=1 ").as_deref(),
        Some("https://example.com/a?b=1")
    );
    assert!(policies::link("HTTP://example.com").is_some());
    for refused in [
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:x",
        "file:///etc/passwd",
        "ftp://example.com",
        "//example.com",
        "example.com",
        "https://user:secret@example.com",
        "https://",
        "",
    ] {
        assert_eq!(policies::link(refused), None, "{refused}");
    }
    assert_eq!(
        policies::link(&format!("https://example.com/{}", "a".repeat(2000))),
        None
    );
}

#[test]
fn a_download_keeps_its_name_under_the_extension_of_its_contents() {
    assert_eq!(
        policies::download_name("Kebijakan 2026.html", "pdf"),
        "Kebijakan 2026.pdf"
    );
    assert_eq!(policies::download_name("../../etc/passwd", "pdf"), "passwd.pdf");
    assert_eq!(policies::download_name("C:\\x\\a\"<b>.exe", "mp4"), "ab.mp4");
    assert_eq!(policies::download_name("...", "pptx"), "materi.pptx");
    assert_eq!(policies::download_name("", "odp"), "materi.odp");
}

#[test]
fn a_beat_counts_the_servers_clock_and_never_more_than_has_passed() {
    let at = |second: i64| Timestamp::from_second(1_800_000_000 + second).unwrap();

    assert_eq!(policies::credit(None, at(0)), 0);
    assert_eq!(policies::credit(Some(at(0)), at(0)), 0);
    assert_eq!(policies::credit(Some(at(0)), at(1)), 1);
    assert_eq!(policies::credit(Some(at(0)), at(30)), 30);
    assert_eq!(policies::credit(Some(at(0)), at(60)), 45);
    assert_eq!(policies::credit(Some(at(0)), at(90)), 45);
    // They were away.
    assert_eq!(policies::credit(Some(at(0)), at(91)), 0);
    assert_eq!(policies::credit(Some(at(10)), at(0)), 0);
}

#[test]
fn a_rule_takes_in_only_those_who_work_here() {
    let department = RuleTarget::Department("operasional".to_owned());
    assert!(policies::matches(&department, &person()));
    assert!(policies::matches(&RuleTarget::Branch("Bandung".to_owned()), &person()));
    assert!(policies::matches(
        &RuleTarget::Position("teknisi".to_owned()),
        &person()
    ));
    assert!(!policies::matches(
        &RuleTarget::Department("Keuangan".to_owned()),
        &person()
    ));
    let joined = |since: &str| RuleTarget::NewHire {
        since: since.parse().unwrap(),
    };
    assert!(policies::matches(&joined("2026-12-01"), &person()));
    assert!(!policies::matches(&joined("2026-12-02"), &person()));

    let left = Person {
        has_left: true,
        ..person()
    };
    let incoming = Person {
        incoming: true,
        ..person()
    };
    for gone in [left, incoming] {
        assert!(!policies::matches(&department, &gone));
        assert!(!policies::matches(&joined("2026-01-01"), &gone));
    }
}

#[test]
fn a_mandatory_course_has_a_due_date() {
    let settings = |mandatory, due_days| {
        policies::settings(CourseSettings {
            mandatory,
            due_days,
            certificate: true,
            validity_months: None,
            renew_days: 30,
        })
    };

    assert_eq!(settings(false, None), Ok(()));
    assert_eq!(settings(true, Some(14)), Ok(()));
    assert_eq!(settings(true, None), Err(CourseRefusal::NeedsDueDays));
    assert_eq!(settings(false, Some(0)), Err(CourseRefusal::BadDueDays));
    assert_eq!(settings(true, Some(366)), Err(CourseRefusal::BadDueDays));
    assert_eq!(
        policies::due_on("2026-12-20".parse().unwrap(), Some(14)),
        Some("2027-01-03".parse().unwrap())
    );
    assert_eq!(policies::due_on("2026-12-20".parse().unwrap(), None), None);
}

#[test]
fn a_question_has_two_to_six_different_answers_and_one_of_them_right() {
    let choice = |options: &[&str], correct| QuestionContent {
        kind: QuestionKind::Choice,
        topic: "  K3   dasar ".to_owned(),
        text: " Apa APAR? ".to_owned(),
        options: options.iter().map(|option| (*option).to_owned()).collect(),
        correct,
    };
    let kept = policies::question(choice(&[" Alat pemadam ", "Alat tulis"], 0)).unwrap();
    assert_eq!(
        (kept.topic.as_str(), kept.text.as_str(), kept.options[0].as_str()),
        ("K3 dasar", "Apa APAR?", "Alat pemadam")
    );
    for (options, correct, refusal) in [
        (&["satu"][..], 0, QuestionRefusal::BadOptions),
        (&["a", "b", "c", "d", "e", "f", "g"], 0, QuestionRefusal::BadOptions),
        (&["a", " A "], 0, QuestionRefusal::BadOptions),
        (&["a", " "], 0, QuestionRefusal::BadOptions),
        (&["a", "b"], 2, QuestionRefusal::BadCorrect),
    ] {
        assert_eq!(
            policies::question(choice(options, correct)),
            Err(refusal),
            "{options:?}"
        );
    }
    let boolean = QuestionContent {
        kind: QuestionKind::Boolean,
        ..choice(&["apa saja"], 1)
    };
    assert_eq!(policies::question(boolean).unwrap().options, ["Benar", "Salah"]);
}

#[test]
fn a_quiz_has_limits_the_server_can_keep() {
    let fine = QuizSettings {
        pass_score: 70,
        time_limit_minutes: Some(30),
        max_attempts: 3,
        draw: Some(2),
    };
    assert_eq!(policies::quiz(fine, 5), Ok(()));
    let cases = [
        (QuizSettings { pass_score: 0, ..fine }, 5, QuizRefusal::BadPassScore),
        (
            QuizSettings {
                pass_score: 101,
                ..fine
            },
            5,
            QuizRefusal::BadPassScore,
        ),
        (
            QuizSettings {
                max_attempts: 0,
                ..fine
            },
            5,
            QuizRefusal::BadAttempts,
        ),
        (
            QuizSettings {
                max_attempts: 21,
                ..fine
            },
            5,
            QuizRefusal::BadAttempts,
        ),
        (
            QuizSettings {
                time_limit_minutes: Some(0),
                ..fine
            },
            5,
            QuizRefusal::BadTimeLimit,
        ),
        (
            QuizSettings {
                time_limit_minutes: Some(241),
                ..fine
            },
            5,
            QuizRefusal::BadTimeLimit,
        ),
        (fine, 0, QuizRefusal::BadQuestions),
        (fine, 101, QuizRefusal::BadQuestions),
        (fine, 1, QuizRefusal::BadDraw),
        (QuizSettings { draw: Some(0), ..fine }, 5, QuizRefusal::BadDraw),
    ];
    for (settings, chosen, refusal) in cases {
        assert_eq!(policies::quiz(settings, chosen), Err(refusal), "{settings:?} {chosen}");
    }
}

#[test]
fn the_score_is_counted_by_the_place_shown_and_passing_exactly_passes() {
    let item = |id, correct| QuizItem {
        id,
        question_id: id,
        content: QuestionContent {
            kind: QuestionKind::Choice,
            topic: String::new(),
            text: "?".to_owned(),
            options: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
            correct,
        },
    };
    let shown = |item, order: &[u8]| Presented {
        item,
        order: order.to_vec(),
    };
    let items = [item(1, 2), item(2, 0), item(3, 1)];
    let presented = [shown(1, &[2, 0, 1]), shown(2, &[1, 2, 0]), shown(3, &[0, 1, 2])];
    // Right, a place never shown, and left out; a question that was not asked counts for nothing.
    let (answers, correct) = policies::grade(&items, &presented, &[(1, 0), (2, 9), (99, 0)]);
    assert_eq!(correct, 1);
    assert_eq!(answers, [(1, Some(2)), (2, None), (3, None)]);

    assert!(policies::passes(7, 10, 70));
    assert!(!policies::passes(6, 9, 67));
    assert!(policies::passes(2, 3, 66));
    assert!(!policies::passes(0, 0, 1));
    assert_eq!(policies::percent(2, 3), 66);
    assert_eq!(policies::percent(0, 0), 0);

    let deadline = Timestamp::from_second(1_800_000_000).unwrap();
    let after = |seconds| Timestamp::from_second(1_800_000_000 + seconds).unwrap();
    assert!(!policies::late(Some(deadline), after(0)));
    assert!(!policies::late(Some(deadline), after(policies::SUBMIT_GRACE)));
    assert!(policies::late(Some(deadline), after(policies::SUBMIT_GRACE + 1)));
    assert!(!policies::late(None, after(100_000)));
}

#[test]
fn standing_counts_every_attempt_and_the_extra_ones() {
    let settings = QuizSettings {
        pass_score: 70,
        time_limit_minutes: None,
        max_attempts: 2,
        draw: None,
    };
    let attempt = |status, correct, passed| Attempt {
        id: 1,
        enrollment_id: 1,
        employee_id: 1,
        version_id: 1,
        number: 1,
        status,
        started_at: Timestamp::from_second(0).unwrap(),
        deadline_at: None,
        submitted_at: None,
        presented: Vec::new(),
        correct,
        total: 4,
        passed,
    };
    let failed = [
        attempt(AttemptStatus::Submitted, 2, false),
        attempt(AttemptStatus::Expired, 0, false),
    ];
    let standing = policies::quiz_standing(settings, &failed, 0);
    assert_eq!((standing.used, standing.allowed, standing.best), (2, 2, Some(50)));
    assert!(standing.exhausted());
    assert!(!policies::quiz_standing(settings, &failed, 1).exhausted());
    let open = [attempt(AttemptStatus::Open, 0, false)];
    assert_eq!(policies::quiz_standing(settings, &open, 0).best, None);
    assert!(!policies::quiz_standing(settings, &open, 0).exhausted());
}

#[test]
fn a_certificate_runs_out_and_is_renewed_on_time() {
    let day = |text: &str| text.parse::<Date>().unwrap();

    assert_eq!(
        policies::expires_on(day("2026-12-14"), Some(12)),
        Some(day("2027-12-14"))
    );
    assert_eq!(
        policies::expires_on(day("2027-01-31"), Some(1)),
        Some(day("2027-02-28"))
    );
    assert_eq!(policies::expires_on(day("2026-12-14"), None), None);
    let expires = day("2027-12-14");
    assert!(!policies::renewal_due(expires, 30, day("2027-11-13")));
    assert!(policies::renewal_due(expires, 30, day("2027-11-14")));
    assert!(policies::renewal_due(expires, 0, expires));
    assert!(!policies::renewal_due(expires, 0, day("2027-12-13")));
    assert_eq!(policies::days_until(day("2026-12-14"), day("2027-01-13")), 30);
    assert_eq!(policies::days_until(day("2026-12-14"), day("2026-12-13")), -1);
    assert_eq!(
        policies::serial(" abcd efgh-ijkl mnop ").as_deref(),
        Some("ABCD-EFGH-IJKL-MNOP")
    );
    for wrong in ["ABCD-EFGH-IJKL-MNO", "ABCD-EFGH-IJKL-MNOPQ", "ABCD_EFGH_IJKL_MNOP", ""] {
        assert_eq!(policies::serial(wrong), None, "{wrong}");
    }
    assert_eq!(policies::spoken_day(day("2026-12-14")), "14 Desember 2026");
}

/// A certificate is renewed at most half its validity ahead, or the course would be due again as
/// soon as it was done.
#[test]
fn a_certificate_is_not_renewed_right_after_it_is_earned() {
    let settings = |certificate, validity_months, renew_days| {
        policies::settings(CourseSettings {
            mandatory: false,
            due_days: None,
            certificate,
            validity_months,
            renew_days,
        })
    };
    for (months, most) in [(1, 15), (2, 30), (6, 90), (11, 165)] {
        assert_eq!(settings(true, Some(months), most), Ok(()), "{months} months");
        assert_eq!(
            settings(true, Some(months), most + 1),
            Err(CourseRefusal::RenewsTooSoon(most)),
            "{months} months"
        );
    }
    // Where no certificate is given or it never runs out, nothing is renewed.
    assert_eq!(settings(false, Some(1), 30), Ok(()));
    assert_eq!(settings(true, None, 180), Ok(()));
}
