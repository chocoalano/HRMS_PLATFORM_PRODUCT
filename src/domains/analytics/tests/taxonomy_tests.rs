//! What each audit action is: the one place that says so, and that no action is left out of it. The
//! scan reads the sources of every domain, so an action added tomorrow cannot pass without a category
//! and a label.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::domains::analytics::domain::taxonomy::{
    self, Category, GATED_EXPORTS, OUTSIDE_EVENTS, SENSITIVE_ACTIONS, SENSITIVE_ELSEWHERE, SENSITIVE_EXPORTS_ALSO,
    actions_of, category_of, classify, is_sensitive, known_actions, label_of, leaves_without_gate, meta_keys,
    object_of,
};

#[test]
fn no_label_names_the_product_and_each_uses_the_words_of_the_pages() {
    for action in known_actions() {
        let label = label_of(action).expect("every known action has a label");
        for word in ["HRMS", "upah dini", "swafoto"] {
            assert!(!label.contains(word), "{action}: {label}");
        }
    }
    assert_eq!(
        label_of("earned_wage.policy_saved"),
        Some("Kebijakan upah lebih awal disimpan")
    );
    assert_eq!(
        label_of("attendance.selfie_viewed"),
        Some("Foto selfie absensi dilihat")
    );
}

fn source(path: &str) -> String {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// What is between the first quotes of the text after `=> `, for the lines that have one.
fn quoted_after_arrow(line: &str) -> Option<&str> {
    let rest = line.split_once("=> \"")?.1;

    rest.split_once('"').map(|(literal, _)| literal)
}

/// An audit action is `domain.name`: lower case and underscores, one dot. The event names of the
/// outbox (`hrms.employee.created.v1`) have more dots and are not actions.
fn is_action(literal: &str) -> bool {
    let mut parts = literal.split('.');
    let (Some(domain), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let plain = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c == '_');

    plain(domain) && plain(name)
}

/// Every action the domains name in their `events.rs`, with the domain that names it.
fn actions_in_the_domains() -> BTreeMap<String, String> {
    let domains = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/domains");
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(domains).unwrap().flatten() {
        let events = entry.path().join("domain/events.rs");
        let Ok(code) = fs::read_to_string(&events) else {
            continue;
        };
        for literal in code
            .lines()
            .filter_map(quoted_after_arrow)
            .filter(|text| is_action(text))
        {
            found.insert(literal.to_owned(), entry.file_name().to_string_lossy().into_owned());
        }
    }

    found
}

#[test]
fn every_audit_action_in_the_domains_is_classified_and_labelled() {
    let found = actions_in_the_domains();
    // A scan that finds almost nothing is a broken scan, not a clean one.
    assert!(
        found.len() >= 340,
        "the scan found {} actions; the domains name 348",
        found.len()
    );
    let domains: BTreeSet<&str> = found.values().map(String::as_str).collect();
    assert!(domains.len() >= 16, "the scan reached only {domains:?}");

    let unclassified: Vec<&str> = found
        .keys()
        .map(String::as_str)
        .filter(|action| category_of(action).is_none())
        .collect();
    let unlabelled: Vec<&str> = found
        .keys()
        .map(String::as_str)
        .filter(|action| label_of(action).is_none())
        .collect();
    assert!(
        unclassified.is_empty() && unlabelled.is_empty(),
        "give these a category in analytics/domain/taxonomy.rs:\n{}\nand these a label:\n{}",
        unclassified.join("\n"),
        unlabelled.join("\n")
    );
    for action in found.keys() {
        let classified = classify(action).unwrap_or_else(|| panic!("{action} is not classified"));
        assert!(!classified.label.trim().is_empty(), "{action} has an empty label");
    }
}

#[test]
fn the_taxonomy_names_no_action_that_does_not_exist() {
    let found = actions_in_the_domains();
    let stale: Vec<&str> = known_actions()
        .into_iter()
        .filter(|action| !found.contains_key(*action) && !OUTSIDE_EVENTS.contains(action))
        .collect();

    assert!(
        stale.is_empty(),
        "labelled, but no domain names them:\n{}",
        stale.join("\n")
    );
}

/// The actions that are written where a domain does not list them in `events.rs`, each found in the
/// source that writes it.
#[test]
fn the_actions_written_outside_the_event_lists_are_still_written() {
    let mut files = Vec::new();
    fn walk(at: &Path, files: &mut Vec<String>) {
        for entry in fs::read_dir(at).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let name = path.display().to_string();
                if !name.contains("/tests/") && !name.ends_with("taxonomy.rs") {
                    files.push(fs::read_to_string(&path).unwrap());
                }
            }
        }
    }
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);

    assert!(!OUTSIDE_EVENTS.is_empty());
    for action in OUTSIDE_EVENTS {
        let quoted = format!("\"{action}\"");
        assert!(
            files.iter().any(|code| code.contains(&quoted)),
            "nothing writes {action} any more"
        );
        assert!(classify(action).is_some(), "{action} is not classified");
    }
}

#[test]
fn the_label_table_is_sorted_unique_and_each_label_says_one_thing() {
    let actions = known_actions();
    let mut sorted = actions.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(actions, sorted, "keep the table sorted by action, without repeats");

    let mut labels: Vec<&str> = actions.iter().filter_map(|action| label_of(action)).collect();
    assert_eq!(labels.len(), actions.len());
    labels.sort_unstable();
    let before = labels.len();
    labels.dedup();
    assert_eq!(labels.len(), before, "two actions share a label");
    for label in labels {
        assert_eq!(label, label.trim());
        assert!(label.chars().next().is_some_and(char::is_uppercase), "{label}");
        assert!(!label.contains('_') && !label.contains('.'), "{label} shows a code");
    }
}

/// Which actions were counted when this was written; a change here is a decision, not a slip.
#[test]
fn every_category_has_actions_and_the_spot_checks_hold() {
    for category in Category::ALL {
        assert!(!actions_of(category).is_empty(), "{category:?} has no action");
        assert_eq!(Category::parse(category.as_str()), Some(category));
        assert!(!category.label().is_empty());
    }
    assert_eq!(Category::parse("nothing"), None);

    let expected = [
        ("employee.created", Category::Change),
        ("employee.identity_updated", Category::Change),
        ("payroll.salary_recorded", Category::Change),
        ("attendance.clocked_in", Category::Change),
        ("employee.asset_returned", Category::Change),
        ("leave.approved", Category::Decision),
        ("employee.identity_export_approved", Category::Decision),
        ("performance.plan_returned", Category::Decision),
        ("signature.signed", Category::Decision),
        ("analytics.anomaly_acknowledged", Category::Decision),
        ("analytics.anomaly_dismissed", Category::Decision),
        ("employee.identity_viewed", Category::Access),
        ("payroll.payslip_viewed", Category::Access),
        ("ats.candidate_cv_downloaded", Category::Access),
        ("analytics.report_run", Category::Access),
        ("employee.exported", Category::Export),
        ("payroll.exported", Category::Export),
        ("employee.identity_exported", Category::Export),
        ("analytics.report_export_downloaded", Category::Export),
        ("access.updated", Category::Security),
        ("employee.access_invited", Category::Security),
        ("analytics.report_export_revoked", Category::Security),
        ("analytics.report_export_refused", Category::Security),
        ("audit.correction_recorded", Category::Change),
        ("audit.retention_set", Category::Security),
        ("audit.legal_hold_placed", Category::Security),
        ("audit.legal_hold_released", Category::Security),
        ("organization.delegated", Category::Security),
        ("integrations.endpoint_saved", Category::Integration),
        ("payroll.export_mismatched", Category::Integration),
        ("earned_wage.status_checked", Category::Integration),
        ("attendance.selfies_purged", Category::System),
        ("leave.accrued", Category::System),
        ("ats.offer_no_response", Category::System),
    ];
    for (action, category) in expected {
        assert_eq!(category_of(action), Some(category), "{action}");
    }
}

#[test]
fn an_action_nobody_classified_has_neither_category_nor_label() {
    for action in [
        "employee.exploded",
        "nowhere.created",
        "employee",
        "",
        "hrms.employee.created.v1",
        "Employee.Created",
    ] {
        assert_eq!(category_of(action), None, "{action:?}");
        assert_eq!(label_of(action), None, "{action:?}");
        assert!(classify(action).is_none(), "{action:?}");
    }
    // A verb the rules know does not make an action of a domain that has none.
    assert_eq!(category_of("nowhere.thing_saved"), None);
}

/// The names `employees` keeps as its sensitive ones, read from its source, as the audit actions they are.
fn employees_sensitive() -> (BTreeSet<String>, BTreeSet<String>) {
    let oversight = source("src/domains/employees/domain/oversight.rs");
    let events = source("src/domains/employees/domain/events.rs");

    let list = |name: &str| -> String {
        let from = oversight
            .find(&format!("pub const {name}"))
            .unwrap_or_else(|| panic!("{name} is gone"));
        let body = &oversight[from..];
        let open = body.find("= [").unwrap() + 3;
        let close = body[open..].find("];").unwrap();

        body[open..open + close].to_owned()
    };

    let mut variants = BTreeMap::new();
    for line in events.lines() {
        if let (Some(name), Some(literal)) = (line.trim().strip_prefix("Self::"), quoted_after_arrow(line))
            && let Some((variant, _)) = name.split_once(' ')
        {
            variants.insert(variant.to_owned(), literal.to_owned());
        }
    }
    let own: BTreeSet<String> = list("SENSITIVE_ACTIONS")
        .split(',')
        .filter_map(|item| item.trim().strip_prefix("AuditAction::"))
        .map(|variant| {
            variants
                .get(variant.trim())
                .unwrap_or_else(|| panic!("no action named {variant}"))
                .clone()
        })
        .collect();
    let elsewhere: BTreeSet<String> = list("SENSITIVE_ELSEWHERE")
        .split(',')
        .filter_map(|item| item.trim().strip_prefix('"')?.strip_suffix('"'))
        .map(str::to_owned)
        .collect();

    (own, elsewhere)
}

#[test]
fn sensitive_lists_match_employees_oversight() {
    let (own, elsewhere) = employees_sensitive();

    assert_eq!(own.len(), 10, "the reading of employees' own list broke: {own:?}");
    assert_eq!(
        elsewhere.len(),
        10,
        "the reading of the list for other domains broke: {elsewhere:?}"
    );
    let ours: BTreeSet<String> = SENSITIVE_ACTIONS.iter().map(|action| (*action).to_owned()).collect();
    let others: BTreeSet<String> = SENSITIVE_ELSEWHERE.iter().map(|action| (*action).to_owned()).collect();

    assert_eq!(ours, own, "the copy of SENSITIVE_ACTIONS is not employees'");
    assert_eq!(others, elsewhere, "the copy of SENSITIVE_ELSEWHERE is not employees'");
    for action in own.iter().chain(&elsewhere) {
        assert!(is_sensitive(action), "{action}");
        assert!(
            classify(action).is_some_and(|classified| classified.sensitive),
            "{action}"
        );
    }
    assert!(!is_sensitive("leave.approved"));
    assert!(!is_sensitive("employee.created"));
}

#[test]
fn what_leaves_without_the_gate_is_the_exports_with_sensitive_rows_that_the_gate_does_not_carry() {
    for action in GATED_EXPORTS.iter().chain(&SENSITIVE_EXPORTS_ALSO) {
        assert_eq!(category_of(action), Some(Category::Export), "{action} is not an export");
    }
    // Each file that goes through the gate is told apart from each that does not.
    for gated in ["employee.identity_exported", "analytics.report_export_downloaded"] {
        assert!(GATED_EXPORTS.contains(&gated), "{gated}");
        assert!(!leaves_without_gate(gated), "{gated}");
    }
    for open in [
        "employee.exported",
        "payroll.exported",
        "payroll.withholding_exported",
        "performance.report_exported",
        "earned_wage.exposure_exported",
    ] {
        assert!(leaves_without_gate(open), "{open}");
    }
    // Exports whose rows are not sensitive are listed, and not marked.
    for plain in [
        "attendance.recap_exported",
        "lms.report_exported",
        "ats.report_exported",
    ] {
        assert_eq!(category_of(plain), Some(Category::Export));
        assert!(!leaves_without_gate(plain), "{plain}");
    }
    // Only an export can leave without a gate: seeing a payslip is not a file taken.
    assert!(!leaves_without_gate("payroll.payslip_viewed"));
    assert!(!leaves_without_gate("employee.identity_updated"));
    assert!(!leaves_without_gate("employee.unknown_thing"));
}

#[test]
fn object_is_parsed_from_subject() {
    let object = |subject: &str| object_of(subject).map(|object| (object.kind, object.id));

    assert_eq!(object("employee:7"), Some(("employee".to_owned(), 7)));
    assert_eq!(object("analytics_export:31"), Some(("analytics_export".to_owned(), 31)));
    assert_eq!(object("employee:007"), Some(("employee".to_owned(), 7)));
    assert_eq!(
        object("import:18446744073709551615"),
        Some(("import".to_owned(), u64::MAX))
    );

    // Whatever is not `kind:id` has no object.
    for strange in [
        "",
        "E-001",
        "employees",
        "employee:",
        ":7",
        "employee:abc",
        "employee:7:extra",
        "payroll:2026-12",
        "payroll:withholding:2026",
        "employee:-7",
        "employee:+7",
        "employee: 7",
        "Employee:7",
        "employee:18446744073709551616",
        "user:7 ",
    ] {
        assert_eq!(object(strange), None, "{strange:?}");
    }
}

#[test]
fn the_module_keeps_no_state_of_its_own() {
    // The same answer however often it is asked: the taxonomy is a table, not a cache.
    let once = classify("payroll.exported");
    let again = classify("payroll.exported");
    assert_eq!(once, again);
    assert!(taxonomy::known_actions().len() >= 348);
}

/// What may never be shown of a row whatever the action: it names or describes a person.
const NAMES_A_PERSON: [&str; 16] = [
    "address",
    "bank",
    "email",
    "full_name",
    "name",
    "nik",
    "note",
    "npwp",
    "password",
    "phone",
    "reason",
    "salary",
    "secret",
    "token",
    "wage",
    "amount",
];

#[test]
fn meta_keys_are_plain_sorted_and_say_nothing_of_a_person() {
    let mut checked = 0;
    for action in known_actions() {
        let keys = meta_keys(action);
        assert!(!keys.is_empty(), "{action} may show no key of its meta at all");
        let mut sorted = keys.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            keys,
            sorted.as_slice(),
            "{action}: keep the keys sorted, without repeats"
        );
        for key in keys {
            assert!(
                key.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{action}: {key} is not a plain key"
            );
            assert!(
                !NAMES_A_PERSON
                    .iter()
                    .any(|word| key.split('_').any(|part| part == *word)),
                "{action}: {key} says something of a person"
            );
            checked += 1;
        }
    }
    assert!(checked > 1000, "only {checked} keys were checked");

    // What an action says of itself is held to, in place of the common ones.
    assert_eq!(meta_keys("audit.correction_recorded"), ["audit_event_id", "kind"]);
    assert_eq!(meta_keys("audit.legal_hold_placed"), ["hold_id", "scope"]);
    assert_eq!(meta_keys("audit.legal_hold_released"), ["hold_id", "scope"]);
    assert_eq!(meta_keys("audit.retention_set"), ["category", "previous", "years"]);
    assert_eq!(meta_keys("analytics.anomaly_acknowledged"), ["finding", "rule"]);
    assert_eq!(meta_keys("analytics.anomaly_dismissed"), ["finding", "rule"]);
    assert!(meta_keys("employee.exported").contains(&"count"));
    assert!(!meta_keys("employee.exported").contains(&"filters"));
    // An action nobody classified has none: nobody knows what its meta holds.
    for action in ["nowhere.exploded", "employee.exploded", "", "hrms.employee.created.v1"] {
        assert!(meta_keys(action).is_empty(), "{action:?}");
    }
}
