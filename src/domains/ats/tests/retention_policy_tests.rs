//! How long a record is kept and what becomes of it, worked out from dates alone.

use laravel::time::civil::Date;

use crate::domains::ats::{
    CandidateStatus, ConsentTerm, Held, Removal, RetentionMode, RetentionSettings, kept_until, removal_due,
    valid_months,
};

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

/// Turned down on 1 March 2027, on a consent given on 1 January 2027.
fn rejected() -> Held {
    Held {
        status: CandidateStatus::Rejected,
        created_on: day("2027-01-01"),
        closed_on: Some(day("2027-03-01")),
        running: false,
        consent: Some((
            ConsentTerm {
                obtained_on: day("2027-01-01"),
                expires_on: day("2028-01-01"),
            },
            false,
        )),
        purged: false,
        asked: false,
    }
}

const YEAR: RetentionSettings = RetentionSettings {
    months: 12,
    mode: RetentionMode::Anonymize,
};

#[test]
fn a_record_is_due_only_after_the_last_day_it_is_kept() {
    let held = rejected();

    assert_eq!(kept_until(&held, 12), Some(day("2028-03-01")));
    assert_eq!(removal_due(&held, YEAR, day("2028-03-01")), None);
    assert_eq!(removal_due(&held, YEAR, day("2028-03-02")), Some(Removal::Anonymize));

    let delete = RetentionSettings {
        months: 3,
        mode: RetentionMode::Delete,
    };
    assert_eq!(removal_due(&held, delete, day("2027-06-01")), None);
    assert_eq!(removal_due(&held, delete, day("2027-06-02")), Some(Removal::Delete));
}

#[test]
fn a_consent_obtained_later_starts_the_time_again() {
    let mut held = rejected();
    let term = ConsentTerm {
        obtained_on: day("2027-09-15"),
        expires_on: day("2028-09-15"),
    };
    held.consent = Some((term, false));

    assert_eq!(kept_until(&held, 6), Some(day("2028-03-15")));
    assert_eq!(removal_due(&held, YEAR, day("2028-09-15")), None);
    assert_eq!(removal_due(&held, YEAR, day("2028-09-16")), Some(Removal::Anonymize));
}

#[test]
fn a_consent_that_promised_a_term_is_not_outlived() {
    let mut held = rejected();
    let (term, _) = held.consent.unwrap();
    held.consent = Some((term, true));

    // The older text said twelve months from the day it was given, not from the end of the process.
    assert_eq!(kept_until(&held, 12), Some(day("2028-01-01")));
    assert_eq!(kept_until(&held, 1), Some(day("2027-04-01")));
}

#[test]
fn a_record_with_something_running_is_not_due_until_the_candidate_asks() {
    let mut held = rejected();
    held.status = CandidateStatus::Active;
    held.closed_on = None;
    held.running = true;

    assert_eq!(kept_until(&held, 12), None);
    assert_eq!(removal_due(&held, YEAR, day("2040-01-01")), None);
    held.asked = true;
    assert_eq!(removal_due(&held, YEAR, day("2027-03-02")), Some(Removal::Anonymize));
}

#[test]
fn someone_never_taken_up_is_counted_from_when_they_were_recorded() {
    let mut held = rejected();
    held.status = CandidateStatus::Active;
    held.closed_on = None;
    held.consent = None;

    assert_eq!(kept_until(&held, 2), Some(day("2027-03-01")));
}

#[test]
fn someone_hired_is_cleared_once_and_never_deleted() {
    let mut held = rejected();
    held.status = CandidateStatus::Hired;
    // The application they were hired from still counts as theirs.
    held.running = true;
    let delete = RetentionSettings {
        months: 12,
        mode: RetentionMode::Delete,
    };

    assert_eq!(removal_due(&held, delete, day("2028-03-02")), Some(Removal::Purge));
    held.purged = true;
    assert_eq!(removal_due(&held, delete, day("2040-01-01")), None);
}

#[test]
fn what_is_anonymized_is_left_alone() {
    let mut held = rejected();
    held.status = CandidateStatus::Anonymized;
    held.asked = true;

    assert_eq!(removal_due(&held, YEAR, day("2040-01-01")), None);
}

#[test]
fn a_company_keeps_between_one_and_twelve_months() {
    assert!(!valid_months(0));
    assert!(valid_months(1));
    assert!(valid_months(12));
    assert!(!valid_months(13));
}
