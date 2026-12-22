//! The catalog of metrics: what the code says each one is, apart from any tenant, and the rules that
//! say when a figure may be shown or exported as the company's own.

use std::collections::HashSet;

use super::audience_tests::day;
use crate::domains::analytics::{
    AnalyticsRefusal, Audience, CertState, Certification, MetricClass, MetricDefinition, MetricKey, Period,
    Sensitivity, Settings, Standing, catalog, compute_metrics, dataset, datasets, definition, effective_state,
    is_official, may_certify, may_export, standing,
};

/// What the specification (D1) lists, in the order it lists them.
const SPECIFIED: [&str; 22] = [
    "headcount",
    "joiners",
    "leavers",
    "turnover_rate",
    "turnover_voluntary_rate",
    "turnover_involuntary_rate",
    "workforce_demographics",
    "late_rate",
    "absence_rate",
    "overtime_hours",
    "overtime_cost",
    "leave_days_taken",
    "leave_balance_days",
    "payroll_gross_total",
    "payroll_variance",
    "time_to_hire",
    "offer_acceptance_rate",
    "funnel_conversion",
    "goal_completion",
    "review_completion",
    "course_completion_rate",
    "learning_hours",
];

fn kept(definition: &MetricDefinition, state: CertState) -> Certification {
    Certification {
        key: definition.key,
        version: definition.version,
        state,
        owner_sub: Some("sub-ana".to_owned()),
        certified_by_sub: (state == CertState::Certified).then(|| "sub-budi".to_owned()),
        certified_at: None,
        validation_note: String::new(),
    }
}

fn keys_of(class: MetricClass) -> Vec<&'static str> {
    let mut keys: Vec<&str> = catalog()
        .iter()
        .filter(|one| one.class == class)
        .map(|one| one.key.as_str())
        .collect();
    keys.sort_unstable();

    keys
}

#[test]
fn catalog_has_unique_keys_versions_and_formulas() {
    assert_eq!(catalog().len(), 22);
    assert_eq!(MetricKey::ALL.len(), 22);
    let keys: HashSet<&str> = catalog().iter().map(|one| one.key.as_str()).collect();
    assert_eq!(keys.len(), 22, "a key is used twice");
    let names: HashSet<&str> = catalog().iter().map(|one| one.name).collect();
    assert_eq!(names.len(), 22, "two metrics have the same name");

    for one in catalog() {
        assert!(one.version >= 1, "{} has no version", one.key.as_str());
        assert!(!one.formula.trim().is_empty(), "{} has no formula", one.key.as_str());
        assert!(!one.name.trim().is_empty());
        assert!(
            one.dataset
                .split_once('.')
                .is_some_and(|(domain, name)| !domain.is_empty() && !name.is_empty()),
            "{} reads {}, which is not a dataset of a domain",
            one.key.as_str(),
            one.dataset
        );
    }
}

#[test]
fn every_key_is_in_the_catalog_once_and_reads_back() {
    for key in MetricKey::ALL {
        assert_eq!(definition(key).key, key);
        assert_eq!(MetricKey::parse(key.as_str()), Some(key));
    }
    assert_eq!(MetricKey::parse("headcounts"), None);
    assert_eq!(MetricKey::parse(""), None);
    assert_eq!(MetricKey::parse("Headcount"), None);
}

#[test]
fn the_catalog_is_the_one_the_specification_names() {
    let mut named: Vec<&str> = catalog().iter().map(|one| one.key.as_str()).collect();
    let mut specified = SPECIFIED.to_vec();
    named.sort_unstable();
    specified.sort_unstable();

    assert_eq!(named, specified);
}

#[test]
fn only_money_is_payroll_class_and_only_demographics_are_legal() {
    assert_eq!(
        keys_of(MetricClass::Payroll),
        ["overtime_cost", "payroll_gross_total", "payroll_variance"]
    );
    assert_eq!(keys_of(MetricClass::Legal), ["workforce_demographics"]);
    for one in catalog().iter().filter(|one| one.class == MetricClass::Payroll) {
        assert_eq!(one.sensitivity, Sensitivity::Sensitive, "{}", one.key.as_str());
    }
    for key in SPECIFIED.iter().filter(|key| key.starts_with("payroll_")) {
        assert_eq!(definition(MetricKey::parse(key).unwrap()).class, MetricClass::Payroll);
    }
}

#[test]
fn payroll_figures_are_for_the_whole_company_and_come_from_locked_periods() {
    for one in catalog().iter().filter(|one| one.class == MetricClass::Payroll) {
        assert_eq!(one.floor, Audience::Company, "{}", one.key.as_str());
    }
    for key in [MetricKey::PayrollGrossTotal, MetricKey::PayrollVariance] {
        assert!(definition(key).freshness.is_locked(), "{}", key.as_str());
    }
    assert!(!definition(MetricKey::Headcount).freshness.is_locked());
}

#[test]
fn an_audience_reaches_what_is_as_wide_as_its_floor() {
    assert!(Audience::Company.reaches(Audience::Company));
    assert!(Audience::Company.reaches(Audience::Team));
    assert!(Audience::Branches.reaches(Audience::Department));
    assert!(Audience::Team.reaches(Audience::Team));
    assert!(Audience::Own.reaches(Audience::Own));
    assert!(!Audience::Team.reaches(Audience::Company));
    assert!(!Audience::Department.reaches(Audience::Branches));
    assert!(!Audience::Own.reaches(Audience::Team));
}

#[test]
fn payroll_and_legal_metrics_are_not_official_until_certified() {
    for key in [
        MetricKey::PayrollGrossTotal,
        MetricKey::OvertimeCost,
        MetricKey::WorkforceDemographics,
    ] {
        let one = definition(key);

        assert!(!is_official(one, None));
        assert!(!is_official(one, Some(&kept(one, CertState::Draft))));
        assert!(!is_official(one, Some(&kept(one, CertState::Retired))));
        assert!(is_official(one, Some(&kept(one, CertState::Certified))));
        // No number at all, and nothing to export, until then.
        assert_eq!(standing(one, None), Standing::Hidden, "{}", key.as_str());
        assert_eq!(standing(one, Some(&kept(one, CertState::Draft))), Standing::Hidden);
        assert_eq!(
            standing(one, Some(&kept(one, CertState::Certified))),
            Standing::Official
        );
        assert!(!may_export(one, None));
        assert!(may_export(one, Some(&kept(one, CertState::Certified))));
    }
}

#[test]
fn an_operational_metric_is_shown_labelled_until_certified() {
    let one = definition(MetricKey::LateRate);

    assert_eq!(standing(one, None), Standing::Unofficial);
    assert_eq!(standing(one, Some(&kept(one, CertState::Draft))), Standing::Unofficial);
    assert_eq!(
        standing(one, Some(&kept(one, CertState::Certified))),
        Standing::Official
    );
    assert!(may_export(one, None));
}

#[test]
fn a_retired_metric_is_shown_and_exported_in_no_class() {
    for one in catalog() {
        let retired = kept(one, CertState::Retired);

        assert_eq!(effective_state(one, Some(&retired)), CertState::Retired);
        assert_eq!(standing(one, Some(&retired)), Standing::Hidden, "{}", one.key.as_str());
        assert!(!may_export(one, Some(&retired)));
    }
}

#[test]
fn raising_a_version_returns_the_metric_to_draft() {
    for key in [MetricKey::Headcount, MetricKey::PayrollGrossTotal] {
        let mut next = *definition(key);
        let certified = kept(&next, CertState::Certified);
        assert_eq!(effective_state(&next, Some(&certified)), CertState::Certified);

        next.version += 1;

        assert_eq!(effective_state(&next, Some(&certified)), CertState::Draft);
        assert!(!is_official(&next, Some(&certified)));
        assert!(!may_export(&next, Some(&certified)) || next.class == MetricClass::Operational);
    }
    // Operational figures stay on show, labelled; payroll ones go.
    let mut headcount = *definition(MetricKey::Headcount);
    let certified = kept(&headcount, CertState::Certified);
    headcount.version += 1;
    assert_eq!(standing(&headcount, Some(&certified)), Standing::Unofficial);
    let mut gross = *definition(MetricKey::PayrollGrossTotal);
    let certified = kept(&gross, CertState::Certified);
    gross.version += 1;
    assert_eq!(standing(&gross, Some(&certified)), Standing::Hidden);
}

#[test]
fn a_metric_nobody_has_certified_is_a_draft() {
    for one in catalog() {
        assert_eq!(effective_state(one, None), CertState::Draft);
    }
}

#[test]
fn money_and_the_law_need_a_note_of_what_the_figure_was_checked_against() {
    assert!(MetricClass::Payroll.needs_validation_note());
    assert!(MetricClass::Legal.needs_validation_note());
    assert!(!MetricClass::Operational.needs_validation_note());
}

/// Owner, certifier, note, holders of `analytics.manage`, and what is decided.
type Case<'a> = (
    Option<&'a str>,
    &'a str,
    &'a str,
    &'a [String],
    Result<(), AnalyticsRefusal>,
);

#[test]
fn who_may_certify_is_decided_by_who_owns_the_metric() {
    let both = ["sub-ana".to_owned(), "sub-budi".to_owned()];
    let alone = ["sub-ana".to_owned()];
    let note = "Dicocokkan dengan laporan Finance Desember";

    let table: [Case; 7] = [
        (None, "sub-ana", "", &both, Err(AnalyticsRefusal::NeedsOwner)),
        (Some("sub-ana"), "sub-budi", "", &both, Ok(())),
        (
            Some("sub-ana"),
            "sub-ana",
            "",
            &both,
            Err(AnalyticsRefusal::OwnerIsCertifier),
        ),
        (
            Some("sub-ana"),
            "sub-ana",
            note,
            &both,
            Err(AnalyticsRefusal::OwnerIsCertifier),
        ),
        (
            Some("sub-ana"),
            "sub-ana",
            "",
            &alone,
            Err(AnalyticsRefusal::OwnerIsCertifier),
        ),
        (
            Some("sub-ana"),
            "sub-ana",
            "   ",
            &alone,
            Err(AnalyticsRefusal::OwnerIsCertifier),
        ),
        (Some("sub-ana"), "sub-ana", note, &alone, Ok(())),
    ];
    for (owner, certifier, note, holders, outcome) in table {
        assert_eq!(
            may_certify(owner, certifier, note, holders),
            outcome,
            "owner {owner:?}, certifier {certifier}, note {note:?}, {} holders",
            holders.len()
        );
    }
}

#[test]
fn the_privacy_threshold_has_a_floor_and_the_retention_a_range() {
    let defaults = Settings::default();
    assert_eq!(defaults.privacy_threshold, 5);
    assert_eq!(defaults.output_retention_days, 7);
    assert!(!defaults.confidential_needs_approval);
    assert_eq!(defaults.check(), Ok(()));

    let with = |privacy_threshold, output_retention_days| Settings {
        privacy_threshold,
        output_retention_days,
        ..Settings::default()
    };
    assert_eq!(with(1, 7).check(), Err(AnalyticsRefusal::BadPrivacyThreshold));
    assert_eq!(with(2, 7).check(), Err(AnalyticsRefusal::BadPrivacyThreshold));
    assert_eq!(with(3, 7).check(), Ok(()));
    assert_eq!(with(50, 7).check(), Ok(()));
    assert_eq!(with(51, 7).check(), Err(AnalyticsRefusal::BadPrivacyThreshold));
    assert_eq!(with(5, 0).check(), Err(AnalyticsRefusal::BadRetention));
    assert_eq!(with(5, 1).check(), Ok(()));
    assert_eq!(with(5, 30).check(), Ok(()));
    assert_eq!(with(5, 31).check(), Err(AnalyticsRefusal::BadRetention));
}

#[test]
fn what_changed_in_the_settings_is_named_without_the_values() {
    let before = Settings::default();
    let after = Settings {
        privacy_threshold: 4,
        confidential_needs_approval: true,
        ..before
    };

    assert_eq!(before.changed(&before), Vec::<&str>::new());
    assert_eq!(
        before.changed(&after),
        ["privacy_threshold", "confidential_needs_approval"]
    );
}

/// What is published for the reports to be made of (K5, K6) and for no metric of the catalog.
const FOR_REPORTS: [&str; 3] = ["employees.movements", "ats.requisitions", "performance.results"];

#[test]
fn every_catalog_metric_has_a_dataset_and_a_function() {
    let period = Period {
        from: day("2026-12-01"),
        to: day("2026-12-31"),
    };
    let mut lacking: Vec<String> = Vec::new();
    for one in catalog() {
        if dataset(one.dataset).is_none() {
            lacking.push(format!("{}: no dataset `{}`", one.key.as_str(), one.dataset));
            continue;
        }
        // No rows at all is an answer, never "I do not know how".
        if compute_metrics::compute(one, &[], period, 5) == Err(AnalyticsRefusal::NotComputable) {
            lacking.push(format!("{}: no function over `{}`", one.key.as_str(), one.dataset));
        }
    }

    assert!(lacking.is_empty(), "{lacking:#?}");
    assert_eq!(catalog().len(), 22);
}

#[test]
fn every_dataset_is_read_by_a_metric_or_kept_for_a_report() {
    let read: HashSet<&str> = catalog().iter().map(|one| one.dataset).collect();
    let orphans: Vec<&str> = datasets()
        .iter()
        .map(|spec| spec.key)
        .filter(|key| !read.contains(key) && !FOR_REPORTS.contains(key))
        .collect();

    assert!(orphans.is_empty(), "{orphans:?}");
    // And what is kept for a report is a dataset that exists, and no metric's.
    for key in FOR_REPORTS {
        assert!(dataset(key).is_some(), "{key}");
        assert!(
            !read.contains(key),
            "{key} is read by a metric, so it is not for reports alone"
        );
    }
}
