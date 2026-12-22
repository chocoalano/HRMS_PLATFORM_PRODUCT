//! The pure rules of conversations: who may read a piece of feedback, which of the two someone is in
//! a meeting, and when an action item is reminded of.

use laravel::time::civil::{Date, date};

use crate::domains::performance::{
    Feedback, FeedbackRefusal, Meeting, MeetingContent, MeetingRefusal, MeetingStatus, Side, Visibility, policies,
};

const ANDI: u64 = 2;
const BUDI: u64 = 1;
const CITRA: u64 = 3;

fn feedback(visibility: Visibility) -> Feedback {
    Feedback {
        id: 1,
        author_employee_id: CITRA,
        author_sub: "sub-citra".into(),
        recipient_employee_id: BUDI,
        recipient_sub: "sub-budi".into(),
        visibility,
        body: "Terima kasih".into(),
        given_on: date(2026, 12, 14),
    }
}

/// Whether each of the recipient, their manager, the writer, a colleague, and HR without a record may
/// read it.
fn readers(visibility: Visibility) -> [bool; 5] {
    let of = |sub: &str, employee: Option<u64>| policies::may_read(&feedback(visibility), sub, employee, Some(ANDI));

    [
        of("sub-budi", Some(BUDI)),
        of("sub-andi", Some(ANDI)),
        of("sub-citra", Some(CITRA)),
        of("sub-dewi", Some(4)),
        of("sub-sari", None),
    ]
}

#[test]
fn each_class_of_feedback_has_its_readers() {
    assert_eq!(readers(Visibility::Recipient), [true, false, true, false, false]);
    assert_eq!(readers(Visibility::Manager), [true, true, true, false, false]);
    assert_eq!(readers(Visibility::Company), [true; 5]);
}

#[test]
fn another_account_on_the_recipients_record_reads_nothing_written_for_them() {
    let private = feedback(Visibility::Recipient);

    assert!(!policies::may_read(&private, "sub-sari", Some(BUDI), Some(ANDI)));
}

#[test]
fn a_new_manager_takes_the_place_of_the_former_for_what_was_shared_with_the_manager() {
    let shared = feedback(Visibility::Manager);

    assert!(policies::may_read(&shared, "sub-dewi", Some(4), Some(4)));
    assert!(!policies::may_read(&shared, "sub-andi", Some(ANDI), Some(4)));
}

#[test]
fn feedback_is_for_someone_else_and_says_something() {
    assert_eq!(
        policies::validate_feedback(BUDI, BUDI, "Bagus"),
        Err(FeedbackRefusal::Yourself)
    );
    assert_eq!(
        policies::validate_feedback(BUDI, ANDI, "  "),
        Err(FeedbackRefusal::Empty)
    );
    assert_eq!(
        policies::validate_feedback(BUDI, ANDI, &"a".repeat(policies::MAX_FEEDBACK + 1)),
        Err(FeedbackRefusal::Long)
    );
    assert_eq!(policies::validate_feedback(BUDI, ANDI, "Bagus"), Ok(()));
}

fn meeting() -> Meeting {
    Meeting {
        id: 1,
        manager_employee_id: ANDI,
        report_employee_id: BUDI,
        manager_sub: "sub-andi".into(),
        report_sub: "sub-budi".into(),
        content: MeetingContent {
            scheduled_on: date(2026, 12, 15),
            scheduled_time: None,
            agenda: String::new(),
            shared_notes: String::new(),
        },
        status: MeetingStatus::Planned,
        revision: 1,
    }
}

#[test]
fn a_meeting_has_two_people_by_record_and_account_together() {
    assert_eq!(meeting().side_of("sub-andi", ANDI), Some(Side::Manager));
    assert_eq!(meeting().side_of("sub-budi", BUDI), Some(Side::Report));
    assert_eq!(meeting().side_of("sub-citra", CITRA), None);
    // HR pointing the manager's record at itself, or an account moved to another record.
    assert_eq!(meeting().side_of("sub-sari", ANDI), None);
    assert_eq!(meeting().side_of("sub-andi", CITRA), None);
}

#[test]
fn an_hour_is_written_as_hours_and_minutes() {
    for good in ["00:00", "09:30", "23:59"] {
        assert!(policies::valid_time(good), "{good}");
    }
    for bad in ["24:00", "09:60", "9:00", "0900", "09:0a", ""] {
        assert!(!policies::valid_time(bad), "{bad}");
    }
    let mut content = meeting().content;
    content.scheduled_time = Some("25:00".into());
    assert_eq!(policies::validate_meeting(&content), Err(MeetingRefusal::BadTime));
}

#[test]
fn an_action_item_is_reminded_of_the_day_before_on_the_day_and_weekly_after() {
    let due = date(2026, 12, 15);
    let on = |day: Date| policies::action_reminder(due, day);

    assert_eq!(on(date(2026, 12, 13)), None);
    assert_eq!(on(date(2026, 12, 14)), Some(0));
    assert_eq!(on(date(2026, 12, 15)), Some(0));
    assert_eq!(on(date(2026, 12, 16)), Some(1));
    assert_eq!(on(date(2026, 12, 22)), Some(1));
    assert_eq!(on(date(2026, 12, 23)), Some(2));
    assert_eq!(policies::spoken_day(due), "15 Desember 2026");
}
