//! The catalog and the code say the same: every name that is published is listed, nothing is listed
//! that nobody publishes, and no payload promises free text.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::shared::events::catalog::{self, Class, EVENTS, FREE_TEXT_EXCEPTIONS, FREE_TEXT_KEYS, LABELS};
use crate::shared::events::version_of;

const OPENAPI: &str = include_str!("../../../../docs/03_API_Specifications/openapi_hrms_core.yaml");

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The files of `src` that are not tests, and not the catalog that lists the names.
fn code() -> Vec<PathBuf> {
    fn walk(at: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(at).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    let mut files = Vec::new();
    walk(&root().join("src"), &mut files);
    files
        .into_iter()
        .filter(|path| {
            let shown = path.strip_prefix(root()).unwrap().display().to_string();
            !shown.contains("/tests/") && !shown.starts_with("src/testing/") && shown != "src/shared/events/catalog.rs"
        })
        .collect()
}

/// Every `"hrms.….v<N>"` that the code spells out.
fn literals() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for path in code() {
        let text = fs::read_to_string(&path).unwrap();
        for piece in text.split("\"hrms.").skip(1) {
            let Some((rest, _)) = piece.split_once('"') else {
                continue;
            };
            let name = format!("hrms.{rest}");
            let spelled = rest
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.'));
            if spelled && version_of(&name).is_some() {
                found.insert(name);
            }
        }
    }

    found
}

fn names() -> BTreeSet<String> {
    EVENTS.iter().map(|entry| entry.name.to_owned()).collect()
}

fn labels() -> BTreeSet<String> {
    LABELS.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn every_published_name_is_in_the_catalog_and_every_catalog_name_is_published() {
    let (found, listed, labelled) = (literals(), names(), labels());

    let unlisted: Vec<_> = found
        .difference(&listed)
        .filter(|name| !labelled.contains(*name))
        .collect();
    let unpublished: Vec<_> = listed.difference(&found).collect();
    let stale: Vec<_> = labelled.difference(&found).collect();
    let both: Vec<_> = labelled.intersection(&listed).collect();

    assert!(unlisted.is_empty(), "published and not in the catalog: {unlisted:#?}");
    assert!(
        unpublished.is_empty(),
        "in the catalog and not in the code: {unpublished:#?}"
    );
    assert!(stale.is_empty(), "a label no code spells out: {stale:#?}");
    assert!(both.is_empty(), "both an event and a label: {both:#?}");
}

#[test]
fn a_description_that_names_a_key_writes_it_in_code_and_the_rest_in_indonesian() {
    let cancelled: Vec<_> = EVENTS
        .iter()
        .filter(|entry| entry.description.contains("pending"))
        .collect();

    assert!(!cancelled.is_empty());
    for entry in cancelled {
        assert!(
            entry
                .description
                .contains("`was` berisi keadaan sebelumnya, `pending` atau `approved`"),
            "{}: {}",
            entry.name,
            entry.description
        );
    }
}

#[test]
fn the_catalog_is_in_order_and_each_entry_is_complete() {
    let listed: Vec<_> = EVENTS.iter().map(|entry| entry.name).collect();
    let mut sorted = listed.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(listed, sorted, "names are unique and in order");

    for entry in EVENTS {
        let parts: Vec<_> = entry.name.split('.').collect();
        assert!(parts.len() == 4 && parts[0] == "hrms", "{}", entry.name);
        assert!(version_of(entry.name).is_some(), "{} has no version", entry.name);
        assert!(
            !entry.description.trim().is_empty(),
            "{} has no description",
            entry.name
        );
        assert!(!entry.keys.is_empty(), "{} promises nothing", entry.name);
        let unique: BTreeSet<_> = entry.keys.iter().collect();
        assert_eq!(unique.len(), entry.keys.len(), "{} repeats a key", entry.name);
        for key in entry.keys {
            assert!(
                key.bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
                "{}: `{key}` is not snake case",
                entry.name
            );
        }
    }
}

#[test]
fn catalog_payload_keys_are_promised_and_contain_no_free_text_fields() {
    let mut allowed: Vec<_> = Vec::new();
    for entry in EVENTS {
        for key in entry.keys {
            if FREE_TEXT_KEYS.contains(key) {
                allowed.push((entry.name, *key));
            }
        }
    }

    let mut known = FREE_TEXT_EXCEPTIONS.to_vec();
    known.sort_unstable();
    allowed.sort_unstable();
    assert_eq!(
        allowed, known,
        "a free-text key is promised that is not a written exception"
    );
    assert_eq!(FREE_TEXT_EXCEPTIONS, [("hrms.payroll.cutoff_reopened.v1", "reason")]);
}

#[test]
fn only_an_event_that_is_deprecated_may_carry_free_text() {
    for (name, key) in FREE_TEXT_EXCEPTIONS {
        let entry = catalog::find(name).unwrap_or_else(|| panic!("{name} is not listed"));
        assert!(
            entry.deprecated.is_some(),
            "{name} carries `{key}` and is not deprecated"
        );
        assert!(
            catalog::superseded(name),
            "{name} is deprecated and nothing replaces it"
        );
    }
    // The other way: nothing that is not an exception has a free-text key, deprecated or not.
    for entry in EVENTS.iter().filter(|entry| entry.deprecated.is_none()) {
        assert!(
            !entry.keys.iter().any(|key| FREE_TEXT_KEYS.contains(key)),
            "{} is current and promises free text",
            entry.name
        );
    }
}

#[test]
fn a_deprecated_event_has_a_newer_version_and_says_what_ends_it() {
    let deprecated: Vec<_> = EVENTS.iter().filter(|entry| entry.deprecated.is_some()).collect();
    assert_eq!(
        deprecated.iter().map(|entry| entry.name).collect::<Vec<_>>(),
        ["hrms.payroll.cutoff_reopened.v1"]
    );
    for entry in deprecated {
        let note = entry.deprecated.unwrap();
        assert!(catalog::superseded(entry.name), "{} has no newer version", entry.name);
        assert!(note.contains("Usang") && note.contains("Dihentikan"), "{note}");
    }
    assert!(!catalog::superseded("hrms.payroll.cutoff_reopened.v2"));
    assert!(!catalog::superseded("hrms.payroll.cutoff_locked.v1"));
    assert!(!catalog::superseded("hrms.nothing.here.v1"));
}

#[test]
fn the_second_version_of_the_reopened_period_promises_what_the_first_did_but_the_reason() {
    let v1 = catalog::find("hrms.payroll.cutoff_reopened.v1").unwrap();
    let v2 = catalog::find("hrms.payroll.cutoff_reopened.v2").expect("the .v2 is listed");

    assert_eq!(v2.keys, ["period", "from_state", "from_version", "to_version"]);
    let kept: Vec<_> = v1.keys.iter().filter(|key| **key != "reason").collect();
    assert_eq!(v2.keys.iter().collect::<Vec<_>>(), kept);
    assert!(v2.keys.iter().all(|key| !FREE_TEXT_KEYS.contains(key)));
    assert_eq!(v2.class, v1.class);
    assert!(v2.deprecated.is_none());
}

#[test]
fn the_new_events_promise_identifiers_and_no_text() {
    let keys = |name: &str| {
        catalog::find(name)
            .unwrap_or_else(|| panic!("{name} is not listed"))
            .keys
    };
    let leave = [
        "request_id",
        "employee_id",
        "leave_type_id",
        "starts_on",
        "ends_on",
        "days",
    ];
    let overtime = ["request_id", "employee_id", "work_date", "start_minute", "end_minute"];

    for decision in ["requested", "approved", "rejected"] {
        assert_eq!(keys(&format!("hrms.timeoff.{decision}.v1")), leave);
        assert_eq!(keys(&format!("hrms.overtime.{decision}.v1")), overtime);
    }
    assert_eq!(keys("hrms.timeoff.cancelled.v1"), [&leave[..], &["was"]].concat());
    assert_eq!(keys("hrms.overtime.cancelled.v1"), [&overtime[..], &["was"]].concat());
    assert_eq!(
        keys("hrms.attendance.correction_decided.v1"),
        ["correction", "employee_id", "work_date", "decision"]
    );
    for name in [
        "hrms.timeoff.requested.v1",
        "hrms.overtime.requested.v1",
        "hrms.attendance.correction_decided.v1",
    ] {
        assert_eq!(catalog::find(name).unwrap().class, Class::Personal);
    }
}

#[test]
fn what_carries_money_is_financial() {
    const MONEY: [&str; 12] = [
        "amount",
        "approved_amount",
        "fee",
        "interest_due",
        "interest_total",
        "principal",
        "remaining",
        "requested_amount",
        "total",
        "interest_waived",
        "installments",
        "withdrawals",
    ];
    let wrong: Vec<_> = EVENTS
        .iter()
        .filter(|entry| entry.keys.iter().any(|key| MONEY.contains(key)) && entry.class != Class::Financial)
        .map(|entry| entry.name)
        .collect();

    assert!(
        wrong.is_empty(),
        "money in a payload that is not marked financial: {wrong:?}"
    );
}

#[test]
fn a_payload_is_checked_against_the_keys_the_event_promises() {
    let promised =
        json!({ "request_id": 1, "employee_id": 2, "leave_type_id": 3, "starts_on": "x", "ends_on": "y", "days": 1 });
    assert!(catalog::undeclared_keys("hrms.timeoff.requested.v1", &promised).is_empty());

    let leaking = json!({ "request_id": 1, "reason": "sakit", "attachment": "x" });
    let mut named = catalog::undeclared_keys("hrms.timeoff.requested.v1", &leaking);
    named.sort();
    assert_eq!(named, ["attachment", "reason"]);

    let unknown = catalog::undeclared_keys("hrms.nothing.here.v1", &json!({ "a": 1 }));
    assert_eq!(unknown, ["a"]);
    assert!(catalog::undeclared_keys("hrms.timeoff.requested.v1", &json!(null)).is_empty());
    assert!(catalog::find("hrms.timeoff.requested.v1").is_some());
    assert!(catalog::find("hrms.timeoff.requested.v2").is_none());
}

/// The names the contract lists under `events:`.
fn contract() -> BTreeSet<String> {
    let mut inside = false;
    let mut found = BTreeSet::new();
    for line in OPENAPI.lines() {
        if line.trim_end() == "    events:" {
            inside = true;
        } else if inside {
            match line.trim().strip_prefix("- ") {
                Some(name) => {
                    found.insert(name.to_owned());
                }
                None => break,
            }
        }
    }

    found
}

#[test]
fn the_contract_lists_every_event_of_the_catalog() {
    assert_eq!(contract(), names());
}
