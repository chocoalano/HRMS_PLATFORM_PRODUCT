//! Watching for unusual access: each of the seven rules at its threshold and one step under it, what a
//! scan keeps (once for each window), what a tenant may move, who is told, and who may deal with a
//! finding. The rules are plain functions of their samples; the scan is held to a real trail.

use std::sync::{Arc, Mutex};

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use super::audience_tests::user;
use super::trail_tests::{AUDITOR, KEEPER, NAMELESS, OUTSIDER, at, other_tenant, staff};
use crate::domains::analytics::SettingsRepository as _;
use crate::domains::analytics::application::jobs::queue_scans;
use crate::domains::analytics::application::ports::Ports;
use crate::domains::analytics::domain::anomaly::{
    AccessSample, AnomalyRefusal, BURST_LIMITS, EMPLOYEE_LIMITS, EVIDENCE_LIMIT, Finding, Hit, Kind, NOTE_LENGTH,
    REFUSAL_LIMITS, Rule, Severity, Status, Thresholds, WINDOW_LIMITS, after_hours_export, burst, detect, first_export,
    grant_then_export, grantee_of, kind_of, note, refusals, scanned_actions, scope, sensitive_export, shut_out,
};
use crate::domains::analytics::domain::repositories::AnomalyRepository;
use crate::domains::analytics::domain::taxonomy::{self, Category};
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::infrastructure::records::{AnalyticsAnomalyFinding, AnalyticsSetting};
use crate::domains::analytics::{AccessWatch, Scanned, WorkingHours, manage_settings};
use crate::domains::analytics::{DecideFinding, ScanTenantJob, ports, scan_access};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{TenantScope, zone};
use crate::testing::fixtures::workforce::{Person, joins, let_out, suspends, tenant, told_to};
use crate::testing::fixtures::{break_audit, create, in_tenant, platform, tenant_id};
use laravel::time::civil;

const NOW: &str = "2026-12-14T03:00:00Z";
const DEWI: &str = "sub-dewi";
const EKO: &str = "sub-eko";
const GITA: &str = "sub-gita";
const ANALYST: &str = "sub-analis";

// The rules, one at a time, over samples made by hand.

fn base() -> Timestamp {
    at(NOW)
}

fn day() -> Timestamp {
    at("2026-12-13T17:00:00Z")
}

fn sample(id: u64, actor: &str, kind: Kind, seconds: i64) -> AccessSample {
    AccessSample {
        id,
        at: base() + seconds.seconds(),
        actor_sub: actor.to_owned(),
        actor_user_id: None,
        kind,
        employee: None,
        sensitive: false,
        after_hours: false,
        first_export: false,
        actor_shut_out: false,
        day_start: day(),
        grantee: None,
    }
}

fn read(id: u64, actor: &str, seconds: i64) -> AccessSample {
    sample(id, actor, Kind::Read, seconds)
}

/// `count` rows by one person, all at one moment.
fn together(actor: &str, kind: Kind, count: u64) -> Vec<AccessSample> {
    (0..count).map(|i| sample(i + 1, actor, kind, 0)).collect()
}

/// A person who opened the employees of these numbers, in the day that began at `start`.
fn opened(actor: &str, numbers: impl IntoIterator<Item = u64>, start: Timestamp) -> Vec<AccessSample> {
    numbers
        .into_iter()
        .map(|number| AccessSample {
            employee: Some(number),
            day_start: start,
            ..read(number, actor, number as i64)
        })
        .collect()
}

fn rules(hits: &[Hit]) -> Vec<Rule> {
    hits.iter().map(|hit| hit.rule).collect()
}

#[test]
fn burst_of_30_in_10_minutes() {
    // At the threshold, and one under it.
    let hits = burst(&together(DEWI, Kind::Read, 30), 30, 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].rule, hits[0].actor_sub.as_str(), hits[0].count),
        (Rule::Burst, DEWI, 30)
    );
    assert_eq!(hits[0].severity, Severity::Medium);
    assert_eq!(hits[0].window_start, base());
    assert!(burst(&together(DEWI, Kind::Read, 29), 30, 10).is_empty());

    // The ten minutes are counted from the first row to the last, the last second included.
    let spread = |last: i64| -> Vec<AccessSample> {
        std::iter::once(read(1, DEWI, 0))
            .chain((0..29).map(|i| read(i + 2, DEWI, last)))
            .collect()
    };
    assert_eq!(burst(&spread(600), 30, 10).len(), 1);
    assert!(burst(&spread(601), 30, 10).is_empty());

    // Taking a file counts as much as looking; being refused, or being given a permission, does not.
    let mixed: Vec<AccessSample> = together(DEWI, Kind::Read, 15)
        .into_iter()
        .chain((15..30).map(|i| sample(i + 1, DEWI, Kind::Export, 0)))
        .collect();
    assert_eq!(burst(&mixed, 30, 10).len(), 1);
    let refused: Vec<AccessSample> = together(DEWI, Kind::Read, 29)
        .into_iter()
        .chain([sample(30, DEWI, Kind::Refusal, 0)])
        .collect();
    assert!(burst(&refused, 30, 10).is_empty());

    // Two people each doing half of it are two people doing little.
    let halves: Vec<AccessSample> = together(DEWI, Kind::Read, 15)
        .into_iter()
        .chain((15..30).map(|i| read(i + 1, EKO, 0)))
        .collect();
    assert!(burst(&halves, 30, 10).is_empty());

    // The tenant's own number moves it.
    assert_eq!(burst(&together(DEWI, Kind::Read, 10), 10, 10).len(), 1);
    assert!(burst(&together(DEWI, Kind::Read, 9), 10, 10).is_empty());

    // Three times the threshold is serious; one under that is not.
    assert_eq!(
        burst(&together(DEWI, Kind::Read, 90), 30, 10)[0].severity,
        Severity::High
    );
    assert_eq!(
        burst(&together(DEWI, Kind::Read, 89), 30, 10)[0].severity,
        Severity::Medium
    );

    // A burst is told once for the hour it began in, and again in the next.
    let twice_in_an_hour: Vec<AccessSample> = (0..30)
        .map(|i| read(i + 1, DEWI, 0))
        .chain((0..30).map(|i| read(i + 31, DEWI, 1800)))
        .collect();
    assert_eq!(burst(&twice_in_an_hour, 30, 10).len(), 1);
    let in_two_hours: Vec<AccessSample> = (0..30)
        .map(|i| read(i + 1, DEWI, 0))
        .chain((0..30).map(|i| read(i + 31, DEWI, 5400)))
        .collect();
    assert_eq!(burst(&in_two_hours, 30, 10).len(), 2);
}

#[test]
fn fifty_distinct_employees_in_a_day() {
    let hits = scope(&opened(DEWI, 1..=50, day()), 50);
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule, hits[0].count), (Rule::Scope, 50));
    assert_eq!(hits[0].window_start, day());
    assert_eq!(hits[0].severity, Severity::Medium);
    assert!(scope(&opened(DEWI, 1..=49, day()), 50).is_empty());

    // The same employee again is not another.
    let again: Vec<AccessSample> = opened(DEWI, 1..=49, day())
        .into_iter()
        .chain(opened(DEWI, [7, 8, 9], day()))
        .collect();
    assert!(scope(&again, 50).is_empty());

    // A day is the company's day: half and half over two days is not fifty in one.
    let next = at("2026-12-14T17:00:00Z");
    let split: Vec<AccessSample> = opened(DEWI, 1..=25, day())
        .into_iter()
        .chain(opened(DEWI, 26..=50, next))
        .collect();
    assert!(scope(&split, 50).is_empty());

    // Rows about nobody in particular do not count, and a file taken counts as one opened.
    let nobody: Vec<AccessSample> = opened(DEWI, 1..=49, day())
        .into_iter()
        .chain([read(99, DEWI, 99)])
        .collect();
    assert!(scope(&nobody, 50).is_empty());
    let mut taken = opened(DEWI, 1..=49, day());
    taken.push(AccessSample {
        kind: Kind::Export,
        employee: Some(50),
        day_start: day(),
        ..read(50, DEWI, 50)
    });
    assert_eq!(scope(&taken, 50).len(), 1);

    // The tenant's number moves it; three times the threshold is serious, one under that is not.
    assert_eq!(scope(&opened(DEWI, 1..=10, day()), 10).len(), 1);
    assert!(scope(&opened(DEWI, 1..=9, day()), 10).is_empty());
    assert_eq!(scope(&opened(DEWI, 1..=150, day()), 50)[0].severity, Severity::High);
    assert_eq!(scope(&opened(DEWI, 1..=149, day()), 50)[0].severity, Severity::Medium);
    // The evidence is a few rows, not all of them.
    assert_eq!(
        scope(&opened(DEWI, 1..=150, day()), 50)[0].evidence.len(),
        EVIDENCE_LIMIT
    );
}

#[test]
fn sensitive_export_outside_business_hours_in_tenant_zone() {
    let late = |id: u64| AccessSample {
        sensitive: true,
        after_hours: true,
        ..sample(id, DEWI, Kind::Export, 0)
    };
    let hits = after_hours_export(&[late(1)]);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].rule, hits[0].severity, hits[0].count),
        (Rule::AfterHours, Severity::High, 1)
    );
    assert_eq!(hits[0].evidence, [1]);

    // In the working day, or of a kind that is not watched, or only looked at: nothing.
    let in_hours = AccessSample {
        after_hours: false,
        ..late(1)
    };
    let plain = AccessSample {
        sensitive: false,
        ..late(1)
    };
    let looked = AccessSample {
        kind: Kind::Read,
        ..late(1)
    };
    assert!(after_hours_export(&[in_hours, plain, looked]).is_empty());

    // Three files in the hour are one finding with three rows; another hour is another.
    let three: Vec<AccessSample> = (1..=3).map(late).collect();
    let hits = after_hours_export(&three);
    assert_eq!((hits.len(), hits[0].count), (1, 3));
    let later = AccessSample {
        at: base() + 2.hours(),
        ..late(4)
    };
    assert_eq!(after_hours_export(&[late(1), later]).len(), 2);
}

#[test]
fn first_ever_export() {
    let first = AccessSample {
        first_export: true,
        ..sample(1, DEWI, Kind::Export, 0)
    };
    let hits = first_export(std::slice::from_ref(&first));
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].rule, hits[0].severity, hits[0].window_start),
        (Rule::FirstExport, Severity::Low, base())
    );

    // A second file is no first; a first thing looked at is no export.
    let second = sample(2, DEWI, Kind::Export, 60);
    let looked = AccessSample {
        kind: Kind::Read,
        ..first
    };
    assert!(first_export(&[second, looked]).is_empty());
}

#[test]
fn access_by_suspended_or_departed() {
    let stopped = |id: u64, kind: Kind| AccessSample {
        actor_shut_out: true,
        ..sample(id, DEWI, kind, 0)
    };
    for kind in [Kind::Read, Kind::Export] {
        let hits = shut_out(&[stopped(1, kind)]);
        assert_eq!(hits.len(), 1, "{kind:?}");
        assert_eq!((hits[0].rule, hits[0].severity), (Rule::ShutOut, Severity::High));
    }
    // An account that is let in is not watched by this; being refused is not looking.
    assert!(shut_out(&[read(1, DEWI, 0), stopped(2, Kind::Refusal)]).is_empty());
    // Many rows in the hour are one finding.
    let many: Vec<AccessSample> = (1..=5).map(|id| stopped(id, Kind::Read)).collect();
    let hits = shut_out(&many);
    assert_eq!((hits.len(), hits[0].count), (1, 5));
}

#[test]
fn three_refusals_in_an_hour() {
    let refused = |count: u64, last: i64| -> Vec<AccessSample> {
        (0..count)
            .map(|i| sample(i + 1, DEWI, Kind::Refusal, if i + 1 == count { last } else { 0 }))
            .collect()
    };
    let hits = refusals(&refused(3, 3600), 3);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].rule, hits[0].count, hits[0].severity),
        (Rule::Refusals, 3, Severity::Medium)
    );
    // One under; and three that took longer than the hour.
    assert!(refusals(&refused(2, 3600), 3).is_empty());
    assert!(refusals(&refused(3, 3601), 3).is_empty());
    // Only being refused counts, and only one's own.
    let looked: Vec<AccessSample> = (1..=3).map(|id| read(id, DEWI, 0)).collect();
    assert!(refusals(&looked, 3).is_empty());
    let shared: Vec<AccessSample> = (1..=3)
        .map(|id| sample(id, if id == 1 { EKO } else { DEWI }, Kind::Refusal, 0))
        .collect();
    assert!(refusals(&shared, 3).is_empty());
    // The tenant's number moves it; three times it is serious, one under that is not.
    assert_eq!(refusals(&refused(2, 0), 2).len(), 1);
    assert!(refusals(&refused(1, 0), 2).is_empty());
    assert_eq!(refusals(&refused(9, 0), 3)[0].severity, Severity::High);
    assert_eq!(refusals(&refused(8, 0), 3)[0].severity, Severity::Medium);
}

#[test]
fn permission_grant_then_export_within_24h() {
    let given = |id: u64, to: Option<u64>| AccessSample {
        grantee: to,
        ..sample(id, KEEPER, Kind::Grant, 0)
    };
    let exports = |id: u64, by: u64, seconds: i64| AccessSample {
        actor_user_id: Some(by),
        ..sample(id, EKO, Kind::Export, seconds)
    };
    let day_long = 24 * 60 * 60;

    // The last second of the day counts, the next does not, and nor does a file taken before the grant.
    let hits = grant_then_export(&[given(1, Some(7)), exports(2, 7, day_long)]);
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule, hits[0].actor_sub.as_str()), (Rule::GrantThenExport, EKO));
    assert_eq!(
        (hits[0].severity, hits[0].window_start, hits[0].count),
        (Severity::High, base(), 1)
    );
    assert_eq!(hits[0].evidence, [1, 2]);
    assert!(grant_then_export(&[given(1, Some(7)), exports(2, 7, day_long + 1)]).is_empty());
    assert!(grant_then_export(&[given(1, Some(7)), exports(2, 7, -1)]).is_empty());
    // The same moment is after.
    assert_eq!(grant_then_export(&[given(1, Some(7)), exports(2, 7, 0)]).len(), 1);

    // Someone else's file, a grant to nobody, and a file only looked at, are not it.
    assert!(grant_then_export(&[given(1, Some(7)), exports(2, 8, 60)]).is_empty());
    assert!(grant_then_export(&[given(1, None), exports(2, 7, 60)]).is_empty());
    let looked = AccessSample {
        actor_user_id: Some(7),
        ..read(2, EKO, 60)
    };
    assert!(grant_then_export(&[given(1, Some(7)), looked]).is_empty());
    // Two files after one grant are one finding with both.
    let hits = grant_then_export(&[given(1, Some(7)), exports(2, 7, 60), exports(3, 7, 120)]);
    assert_eq!(
        (hits.len(), hits[0].count, hits[0].evidence.clone()),
        (1, 2, vec![1, 2, 3])
    );
}

#[test]
fn every_rule_runs_with_the_thresholds_it_is_given() {
    let looser = Thresholds {
        burst_accesses: 10,
        burst_minutes: 10,
        distinct_employees: 10,
        refusals: 2,
    };
    let mut samples = together(DEWI, Kind::Read, 10);
    samples.extend((0..2).map(|i| sample(100 + i, EKO, Kind::Refusal, 0)));
    samples.extend(opened(GITA, 1..=10, day()));

    let found = rules(&detect(&samples, &looser));
    assert!(found.contains(&Rule::Burst) && found.contains(&Rule::Refusals) && found.contains(&Rule::Scope));
    assert!(detect(&samples, &Thresholds::default()).is_empty());
    // Each window once, whatever the order it was given in.
    let mut reversed = samples.clone();
    reversed.reverse();
    assert_eq!(detect(&samples, &looser), detect(&reversed, &looser));
}

#[test]
fn thresholds_have_limits_and_a_tenant_never_leaves_them() {
    let kept = Thresholds::default();
    assert_eq!(
        (
            kept.burst_accesses,
            kept.burst_minutes,
            kept.distinct_employees,
            kept.refusals
        ),
        (30, 10, 50, 3)
    );
    assert!(kept.check().is_ok());
    for (low, high) in [BURST_LIMITS, WINDOW_LIMITS, EMPLOYEE_LIMITS, REFUSAL_LIMITS] {
        assert!(low < high);
    }

    let with = |burst: u32, minutes: u32, employees: u32, refused: u32| Thresholds {
        burst_accesses: burst,
        burst_minutes: minutes,
        distinct_employees: employees,
        refusals: refused,
    };
    assert!(with(10, 1, 10, 2).check().is_ok());
    assert!(with(200, 60, 500, 20).check().is_ok());
    for bad in [
        with(9, 10, 50, 3),
        with(201, 10, 50, 3),
        with(0, 10, 50, 3),
        with(30, 0, 50, 3),
        with(30, 61, 50, 3),
        with(30, 10, 9, 3),
        with(30, 10, 501, 3),
        with(30, 10, 50, 1),
        with(30, 10, 50, 21),
    ] {
        assert_eq!(bad.check(), Err(AnomalyRefusal::BadThreshold), "{bad:?}");
        assert!(bad.clamped().check().is_ok());
    }
    assert_eq!(with(5, 0, 1000, 0).clamped(), with(10, 1, 500, 2));
    assert_eq!(
        with(30, 10, 50, 3).changed(&with(31, 15, 50, 4)),
        ["anomaly_burst_accesses", "anomaly_burst_minutes", "anomaly_refusals"]
    );
    assert!(kept.changed(&kept).is_empty());
}

#[test]
fn a_burst_is_counted_within_the_minutes_the_tenant_chose() {
    // Thirty rows spread over twenty minutes, one every 41 seconds or so.
    let spread: Vec<AccessSample> = (0..30).map(|i| read(i + 1, DEWI, (i as i64) * 41)).collect();

    assert!(burst(&spread, 30, 10).is_empty());
    assert_eq!(burst(&spread, 30, 20).len(), 1);
    assert!(burst(&spread, 30, 19).is_empty());
    // One minute is as short as it goes: the rows of a minute are the rows from the first to the last second.
    assert_eq!(burst(&together(DEWI, Kind::Read, 10), 10, 1).len(), 1);
    let two_minutes: Vec<AccessSample> = (0..10).map(|i| read(i + 1, DEWI, (i as i64) * 7)).collect();
    assert_eq!(burst(&two_minutes, 10, 1).len(), 0);
    assert_eq!(burst(&two_minutes, 10, 2).len(), 1);
    // The default of the code is ten minutes.
    let at_ten = Thresholds::default();
    assert_eq!(
        detect(&together(DEWI, Kind::Read, 30), &at_ten).len(),
        detect(
            &together(DEWI, Kind::Read, 30),
            &Thresholds {
                burst_minutes: 10,
                ..at_ten
            }
        )
        .len()
    );
}

#[test]
fn rows_of_the_trail_are_classified_for_the_rules_by_the_taxonomy() {
    for action in taxonomy::actions_of(Category::Access) {
        assert_eq!(kind_of(action), Some(Kind::Read), "{action}");
    }
    for action in taxonomy::actions_of(Category::Export) {
        assert_eq!(kind_of(action), Some(Kind::Export), "{action}");
    }
    assert_eq!(kind_of("analytics.report_export_refused"), Some(Kind::Refusal));
    assert_eq!(kind_of("access.updated"), Some(Kind::Grant));
    for action in [
        "employee.updated",
        "leave.approved",
        "access.branches_updated",
        "nowhere.viewed",
        "",
    ] {
        assert_eq!(kind_of(action), None, "{action:?}");
    }

    let scanned = scanned_actions();
    for action in [
        "employee.identity_viewed",
        "employee.exported",
        "analytics.report_export_refused",
        "access.updated",
    ] {
        assert!(scanned.contains(&action), "{action}");
    }
    for action in ["employee.updated", "leave.approved", "audit.retention_set"] {
        assert!(!scanned.contains(&action), "{action}");
    }
    // Every action it reads is one the taxonomy knows, and none twice.
    let known = taxonomy::known_actions();
    assert!(scanned.iter().all(|action| known.contains(action)));
    let mut sorted = scanned.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), scanned.len());
}

#[test]
fn what_makes_an_export_sensitive() {
    // What `employees` counts as sensitive, and what is about a person's money or assessment.
    for action in [
        "employee.identity_exported",
        "employee.exported",
        "payroll.exported",
        "payroll.withholding_exported",
        "performance.report_exported",
    ] {
        assert!(sensitive_export(action, &json!({})), "{action}");
    }
    assert!(!sensitive_export("attendance.recap_exported", &json!({})));
    // A report's file is as sensitive as the class its trail row says.
    assert!(sensitive_export(
        "analytics.report_export_downloaded",
        &json!({ "class": "sensitive" })
    ));
    for class in ["confidential", "internal"] {
        assert!(
            !sensitive_export("analytics.report_export_downloaded", &json!({ "class": class })),
            "{class}"
        );
    }
    assert!(!sensitive_export("analytics.report_export_downloaded", &json!({})));
}

#[test]
fn a_grant_is_watched_only_for_the_permissions_that_open_the_trail_and_what_is_sensitive() {
    for watched in scan_access::WATCHED_GRANTS {
        let direct = json!({
            "roles_before": [], "roles_after": [],
            "permissions_before": [], "permissions_after": [watched],
        });
        assert_eq!(
            grantee_of(Some("7"), &direct, scan_access::WATCHED),
            Some(7),
            "{watched}"
        );
    }
    // A role that holds one of them is as good as the permission.
    let role = json!({
        "roles_before": ["employee"], "roles_after": ["employee", "hr_manager"],
        "permissions_before": [], "permissions_after": [],
    });
    assert_eq!(grantee_of(Some("7"), &role, scan_access::WATCHED), Some(7));
    let officer = json!({
        "roles_before": [], "roles_after": ["hr_officer"],
        "permissions_before": [], "permissions_after": [],
    });
    assert_eq!(grantee_of(Some("7"), &officer, scan_access::WATCHED), None);
    // What was held already, what is only taken away, and what is not watched, are not a grant.
    let held = json!({
        "roles_before": [], "roles_after": [],
        "permissions_before": [permission::AUDIT_VIEW], "permissions_after": [permission::AUDIT_VIEW],
    });
    let taken = json!({
        "roles_before": ["hr_manager"], "roles_after": [],
        "permissions_before": [permission::AUDIT_VIEW], "permissions_after": [],
    });
    let other = json!({
        "roles_before": [], "roles_after": [],
        "permissions_before": [], "permissions_after": [permission::EMPLOYEES_VIEW],
    });
    for meta in [held, taken, other, json!({}), Value::Null] {
        assert_eq!(grantee_of(Some("7"), &meta, scan_access::WATCHED), None, "{meta}");
    }
    // Whose it is comes from the subject, which must be an account's number.
    let direct = json!({ "roles_after": [], "permissions_after": [permission::AUDIT_VIEW] });
    for subject in [None, Some("abc"), Some("employee:7"), Some("")] {
        assert_eq!(grantee_of(subject, &direct, scan_access::WATCHED), None, "{subject:?}");
    }
}

#[test]
fn a_note_says_something_and_is_not_too_long() {
    assert_eq!(
        note("  Sudah dikonfirmasi ke yang bersangkutan  ").as_deref(),
        Ok("Sudah dikonfirmasi ke yang bersangkutan")
    );
    for blank in ["", "   ", "\n\t"] {
        assert_eq!(note(blank), Err(AnomalyRefusal::NoteRequired), "{blank:?}");
    }
    assert!(note(&"x".repeat(NOTE_LENGTH)).is_ok());
    assert_eq!(note(&"x".repeat(NOTE_LENGTH + 1)), Err(AnomalyRefusal::NoteTooLong));
    // What is counted is what is kept: the spaces around it are not.
    assert!(note(&format!("  {}  ", "x".repeat(NOTE_LENGTH))).is_ok());
}

// The scan, over a trail that is really kept.

async fn world(app: &Application) {
    app.travel_to(at(NOW));
    let platform = platform();
    let _fake = platform.serve();
    staff(app, &platform).await;
    joins(&platform, GITA, "Gita Anggraini");
    joins(&platform, ANALYST, "Analis Metrik");
    Person::with(app, &platform, DEWI, &[permission::EMPLOYEES_VIEW]).await;
    Person::with(app, &platform, EKO, &[permission::EMPLOYEES_VIEW]).await;
    Person::with(app, &platform, GITA, &[permission::EMPLOYEES_VIEW]).await;
    Person::with(app, &platform, ANALYST, &[permission::ANALYTICS_MANAGE]).await;
}

/// A row of the trail as a request writes one, with the number of the account that made it.
async fn trail(by: &str, action: &str, subject: Option<&str>, meta: Value, when: &str) -> u64 {
    let (by, action, subject, when) = (by.to_owned(), action.to_owned(), subject.map(str::to_owned), at(when));
    let account = user(&by).await.id;
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        create!(AuditEvent {
            tenant_id: tenant.id,
            actor_user_id: Some(account),
            actor_sub: Some(by),
            action,
            subject,
            meta: Json(meta),
            created_at: when,
        })
        .await
        .unwrap()
        .id
    })
    .await
}

/// `count` openings of employees one after the other, the first `minutes_ago` before now.
async fn opens(by: &str, count: u64, first_minutes_ago: i64) -> Vec<u64> {
    let mut ids = Vec::new();
    for i in 0..count {
        let when = base() - (first_minutes_ago * 60 - i as i64).seconds();
        ids.push(
            trail(
                by,
                "employee.identity_viewed",
                Some(&format!("employee:{}", i % 7 + 1)),
                json!({}),
                &when.to_string(),
            )
            .await,
        );
    }

    ids
}

async fn scan(until: &str) -> Scanned {
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        scan_access::scan(&ports(), &tenant, at(until)).await.unwrap()
    })
    .await
}

async fn kept() -> Vec<AnalyticsAnomalyFinding> {
    in_tenant("maju-jaya", async || {
        AnalyticsAnomalyFinding::query()
            .order_by(AnalyticsAnomalyFinding::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn found(sub: &str) -> Result<Vec<Finding>, AnomalyRefusal> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    in_tenant("maju-jaya", async || {
        scan_access::findings(&ports(), &tenant, &actor, None).await.unwrap()
    })
    .await
}

fn of_rule(findings: &[AnalyticsAnomalyFinding], rule: Rule, by: &str) -> Vec<AnalyticsAnomalyFinding> {
    findings
        .iter()
        .filter(|finding| finding.rule == rule.as_str() && finding.actor_sub == by)
        .cloned()
        .collect()
}

#[laravel::test(app = create)]
async fn scan_is_idempotent_per_window(app: Application) {
    world(&app).await;
    let evidence = opens(DEWI, 30, 10).await;

    let first = scan(NOW).await;
    assert_eq!((first.examined, first.detected, first.kept.len()), (30, 1, 1));
    let finding = &first.kept[0];
    assert_eq!(
        (finding.rule, finding.actor_sub.as_str(), finding.count),
        (Rule::Burst, DEWI, 30)
    );
    assert_eq!((finding.severity, finding.status), (Severity::Medium, Status::Open));
    assert_eq!(finding.evidence, evidence);
    assert!(finding.handled_by_sub.is_none() && finding.note.is_none());

    // The same window again, and the next quarter of an hour that still sees it: one finding.
    let again = scan(NOW).await;
    assert_eq!((again.detected, again.kept.len()), (1, 0));
    let later = scan("2026-12-14T03:15:00Z").await;
    assert_eq!((later.detected, later.kept.len()), (1, 0));
    assert_eq!(kept().await.len(), 1);

    // A trail with nothing unusual keeps nothing.
    let quiet = scan("2026-12-14T03:30:00Z").await;
    assert_eq!(quiet.kept.len(), 0);
    assert_eq!(kept().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_scan_only_reads_the_trail_and_leaves_no_row_of_its_own(app: Application) {
    world(&app).await;
    opens(DEWI, 30, 10).await;
    let before = in_tenant("maju-jaya", async || AuditEvent::query().count().await.unwrap()).await;

    scan(NOW).await;
    scan(NOW).await;

    let after = in_tenant("maju-jaya", async || AuditEvent::query().count().await.unwrap()).await;
    assert_eq!(after, before);
}

#[laravel::test(app = create)]
async fn a_scan_looks_at_its_window_only(app: Application) {
    world(&app).await;
    // Thirty rows two days ago, and thirty rows after the window ends: neither is in it.
    for i in 0..30 {
        let when = at("2026-12-12T03:00:00Z") + i.seconds();
        trail(
            DEWI,
            "employee.identity_viewed",
            Some("employee:1"),
            json!({}),
            &when.to_string(),
        )
        .await;
    }
    for i in 0..30 {
        let after = at(NOW) + (60 + i).seconds();
        trail(
            EKO,
            "employee.identity_viewed",
            Some("employee:1"),
            json!({}),
            &after.to_string(),
        )
        .await;
    }

    let scanned = scan(NOW).await;
    assert_eq!((scanned.examined, scanned.detected), (0, 0));
    // The window that ends later sees the second thirty.
    let later = scan("2026-12-14T03:30:00Z").await;
    assert_eq!((later.examined, later.kept.len()), (30, 1));
    assert_eq!(later.kept[0].actor_sub, EKO);
}

#[laravel::test(app = create)]
async fn fifty_distinct_employees_in_the_day_of_the_company(app: Application) {
    world(&app).await;
    // Fifty people opened ten minutes apart, from 00:00 to 08:10 in the company's day: seven hours of
    // Monday in Jakarta that began on Sunday's evening in UTC.
    for i in 0..50u64 {
        let when = at("2026-12-13T17:05:00Z") + (i as i64 * 10).minutes();
        trail(
            DEWI,
            "employee.identity_viewed",
            Some(&format!("employee:{}", i + 1)),
            json!({}),
            &when.to_string(),
        )
        .await;
    }

    let scanned = scan("2026-12-14T03:00:00Z").await;
    let hits = of_rule(&kept().await, Rule::Scope, DEWI);
    assert_eq!(hits.len(), 1, "{:?}", scanned.kept);
    assert_eq!(hits[0].count, 50);
    assert_eq!(hits[0].window_start, at("2026-12-13T17:00:00Z"));
    // Ten minutes apart is no burst.
    assert!(of_rule(&kept().await, Rule::Burst, DEWI).is_empty());
}

#[laravel::test(app = create)]
async fn a_sensitive_file_is_after_hours_by_the_clock_of_the_tenant(app: Application) {
    world(&app).await;
    // Monday 18:59 and 19:00 in Jakarta, and Saturday morning.
    trail(
        DEWI,
        "employee.identity_exported",
        Some("employee:1"),
        json!({}),
        "2026-12-14T11:59:00Z",
    )
    .await;
    trail(
        EKO,
        "employee.identity_exported",
        Some("employee:1"),
        json!({}),
        "2026-12-14T12:00:00Z",
    )
    .await;
    trail(
        GITA,
        "employee.identity_exported",
        Some("employee:1"),
        json!({}),
        "2026-12-19T03:00:00Z",
    )
    .await;

    let monday = scan("2026-12-14T12:30:00Z").await;
    assert_eq!(monday.examined, 2);
    assert_eq!(by_rule(&monday.kept, Rule::AfterHours), [EKO]);
    // Each was the first file that person ever took.
    assert_eq!(by_rule(&monday.kept, Rule::FirstExport), [DEWI, EKO]);
    let saturday = scan("2026-12-19T04:00:00Z").await;
    assert_eq!(by_rule(&saturday.kept, Rule::AfterHours), [GITA]);

    // The tenant chose another zone: 11:30 in UTC is half past six in the evening in Jakarta, and half
    // past seven at WITA.
    in_tenant("maju-jaya", async || {
        let chosen = zone::TenantZone::named("Asia/Makassar").unwrap();
        zone::save(TenantScope::of(&tenant().await), &chosen).await.unwrap();
    })
    .await;
    trail(DEWI, "payroll.exported", None, json!({}), "2026-12-21T11:30:00Z").await;
    let makassar = scan("2026-12-21T12:00:00Z").await;
    assert_eq!(by_rule(&makassar.kept, Rule::AfterHours), [DEWI]);
}

fn by_rule(findings: &[Finding], rule: Rule) -> Vec<String> {
    let mut by: Vec<String> = findings
        .iter()
        .filter(|finding| finding.rule == rule)
        .map(|finding| finding.actor_sub.clone())
        .collect();
    by.sort();

    by
}

#[laravel::test(app = create)]
async fn the_first_export_is_the_first_the_person_ever_made(app: Application) {
    world(&app).await;
    // Dewi took a file last month, outside any window; Eko takes his first now.
    trail(DEWI, "employee.exported", None, json!({}), "2026-11-10T03:00:00Z").await;
    trail(DEWI, "employee.exported", None, json!({}), "2026-12-14T02:30:00Z").await;
    trail(EKO, "employee.exported", None, json!({}), "2026-12-14T02:40:00Z").await;
    trail(EKO, "employee.exported", None, json!({}), "2026-12-14T02:45:00Z").await;

    let scanned = scan(NOW).await;

    assert_eq!(by_rule(&scanned.kept, Rule::FirstExport), [EKO]);
    let low = of_rule(&kept().await, Rule::FirstExport, EKO);
    assert_eq!(low[0].severity, "low");
    assert_eq!(low[0].window_start, at("2026-12-14T02:40:00Z"));
}

#[laravel::test(app = create)]
async fn access_by_an_account_that_was_stopped_is_told_of_while_it_is_recent(app: Application) {
    world(&app).await;
    // Dewi is suspended, Eko is let out of the company, Gita is as she was.
    suspends(DEWI).await;
    let_out(EKO).await;
    for sub in [DEWI, EKO, GITA] {
        trail(
            sub,
            "employee.identity_viewed",
            Some("employee:1"),
            json!({}),
            "2026-12-14T02:50:00Z",
        )
        .await;
    }
    // Dewi also looked three hours ago, when it is not known whether she could.
    trail(
        DEWI,
        "employee.identity_viewed",
        Some("employee:2"),
        json!({}),
        "2026-12-13T23:50:00Z",
    )
    .await;

    let scanned = scan(NOW).await;

    assert_eq!(by_rule(&scanned.kept, Rule::ShutOut), [DEWI, EKO]);
    let dewi = of_rule(&kept().await, Rule::ShutOut, DEWI);
    // Only what was recent: the look of three hours ago is not counted as made by a stopped account.
    assert_eq!((dewi[0].count, dewi[0].severity.as_str()), (1, "high"));
    assert_eq!(kept().await.len(), 2);
}

#[laravel::test(app = create)]
async fn three_refusals_in_an_hour_are_one_finding(app: Application) {
    world(&app).await;
    for minute in [0, 20, 40] {
        let when = at("2026-12-14T02:10:00Z") + minute.minutes();
        trail(
            DEWI,
            "analytics.report_export_refused",
            Some("analytics_report:1"),
            json!({ "reason": "spent" }),
            &when.to_string(),
        )
        .await;
    }
    for minute in [0, 20] {
        let when = at("2026-12-14T02:10:00Z") + minute.minutes();
        trail(
            EKO,
            "analytics.report_export_refused",
            Some("analytics_report:1"),
            json!({ "reason": "spent" }),
            &when.to_string(),
        )
        .await;
    }

    let scanned = scan(NOW).await;

    assert_eq!(by_rule(&scanned.kept, Rule::Refusals), [DEWI]);
    let refused = of_rule(&kept().await, Rule::Refusals, DEWI);
    assert_eq!((refused[0].count, refused[0].severity.as_str()), (3, "medium"));
}

#[laravel::test(app = create)]
async fn a_permission_given_and_a_file_taken_within_a_day_is_one_high_finding(app: Application) {
    world(&app).await;
    let (eko, gita) = (user(EKO).await.id, user(GITA).await.id);
    // Eko is given a permission that is watched and takes a file two hours later; Gita is given one that
    // is not and does the same; Dewi takes a file with nothing given.
    let given = trail(
        KEEPER,
        "access.updated",
        Some(&eko.to_string()),
        json!({
            "roles_before": [], "roles_after": [],
            "permissions_before": [], "permissions_after": [permission::ANALYTICS_EXPORT],
        }),
        "2026-12-14T00:00:00Z",
    )
    .await;
    trail(
        KEEPER,
        "access.updated",
        Some(&gita.to_string()),
        json!({
            "roles_before": [], "roles_after": [],
            "permissions_before": [], "permissions_after": [permission::EMPLOYEES_VIEW],
        }),
        "2026-12-14T00:00:00Z",
    )
    .await;
    let taken = trail(EKO, "employee.exported", None, json!({}), "2026-12-14T02:00:00Z").await;
    trail(GITA, "employee.exported", None, json!({}), "2026-12-14T02:00:00Z").await;
    trail(DEWI, "employee.exported", None, json!({}), "2026-12-14T02:00:00Z").await;

    let scanned = scan(NOW).await;

    assert_eq!(by_rule(&scanned.kept, Rule::GrantThenExport), [EKO]);
    let rows = of_rule(&kept().await, Rule::GrantThenExport, EKO);
    assert_eq!((rows[0].severity.as_str(), rows[0].count), ("high", 1));
    assert_eq!(rows[0].window_start, at("2026-12-14T00:00:00Z"));
    assert_eq!(rows[0].evidence.0, [given, taken]);
}

async fn save_watch(sub: &str, wanted: AccessWatch) -> Result<(), AnomalyRefusal> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    in_tenant("maju-jaya", async || {
        manage_settings::save_watch(&ports(), &tenant, &actor, wanted)
            .await
            .unwrap()
    })
    .await
}

async fn watch() -> AccessWatch {
    let scope = TenantScope::of(&tenant().await);
    in_tenant("maju-jaya", async || {
        manage_settings::watch(&ports(), scope).await.unwrap()
    })
    .await
}

async fn watch_of(tenant: &crate::shared::tenancy::Tenant, slug: &str) -> AccessWatch {
    let scope = TenantScope::of(tenant);
    in_tenant(slug, async || manage_settings::watch(&ports(), scope).await.unwrap()).await
}

fn with_numbers(thresholds: Thresholds) -> AccessWatch {
    AccessWatch {
        thresholds,
        ..AccessWatch::default()
    }
}

#[laravel::test(app = create)]
async fn tenant_thresholds_override_within_limits(app: Application) {
    world(&app).await;
    opens(DEWI, 12, 10).await;

    // Twelve is under thirty.
    assert_eq!(watch().await, AccessWatch::default());
    assert!(scan(NOW).await.kept.is_empty());

    // Whoever manages analytics may move it, and not past the limits either way.
    let strict = Thresholds {
        burst_accesses: 10,
        ..Thresholds::default()
    };
    assert_eq!(
        save_watch(AUDITOR, with_numbers(strict)).await,
        Err(AnomalyRefusal::NotAllowed)
    );
    assert_eq!(watch().await, AccessWatch::default());
    for bad in [
        Thresholds {
            burst_accesses: 9,
            ..strict
        },
        Thresholds {
            burst_accesses: 201,
            ..strict
        },
        Thresholds {
            burst_minutes: 0,
            ..strict
        },
        Thresholds {
            burst_minutes: 61,
            ..strict
        },
        Thresholds {
            distinct_employees: 9,
            ..strict
        },
        Thresholds {
            distinct_employees: 501,
            ..strict
        },
        Thresholds { refusals: 1, ..strict },
        Thresholds { refusals: 21, ..strict },
    ] {
        assert_eq!(
            save_watch(ANALYST, with_numbers(bad)).await,
            Err(AnomalyRefusal::BadThreshold),
            "{bad:?}"
        );
    }
    assert_eq!(watch().await, AccessWatch::default());
    assert_eq!(save_watch(ANALYST, with_numbers(strict)).await, Ok(()));
    assert_eq!(watch().await, with_numbers(strict));

    // The trail names what changed and not what it changed to; the same numbers again write nothing.
    assert_eq!(save_watch(ANALYST, with_numbers(strict)).await, Ok(()));
    let entries = audited("analytics.settings_saved").await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].meta.0, json!({ "changed": ["anomaly_burst_accesses"] }));

    // Now twelve is over ten.
    let scanned = scan(NOW).await;
    assert_eq!(by_rule(&scanned.kept, Rule::Burst), [DEWI]);

    // What a row says outside the limits is brought back within them when it is read.
    let scope = TenantScope::of(&tenant().await);
    in_tenant("maju-jaya", async || {
        update!(AnalyticsSetting::query().filter(AnalyticsSetting::tenant_id.eq(scope.id())) {
            anomaly_burst_accesses: Some(1),
            anomaly_burst_minutes: Some(0),
            anomaly_distinct_employees: Some(9000),
            anomaly_refusals: Some(0),
        })
        .await
        .unwrap();
    })
    .await;
    let read = watch().await.thresholds;
    assert_eq!(
        (
            read.burst_accesses,
            read.burst_minutes,
            read.distinct_employees,
            read.refusals
        ),
        (10, 1, 500, 2)
    );
}

#[laravel::test(app = create)]
async fn the_window_of_a_burst_is_the_tenants_to_move(app: Application) {
    world(&app).await;
    // Thirty openings one every forty seconds: twenty minutes, so not a burst of ten.
    for i in 0..30 {
        let when = base() - (20 * 60 - i * 40).seconds();
        trail(
            DEWI,
            "employee.identity_viewed",
            Some("employee:1"),
            json!({}),
            &when.to_string(),
        )
        .await;
    }
    assert!(by_rule(&scan(NOW).await.kept, Rule::Burst).is_empty());

    let longer = Thresholds {
        burst_minutes: 20,
        ..Thresholds::default()
    };
    assert_eq!(save_watch(ANALYST, with_numbers(longer)).await, Ok(()));
    assert_eq!(by_rule(&scan(NOW).await.kept, Rule::Burst), [DEWI]);
    let entries = audited("analytics.settings_saved").await;
    assert_eq!(entries[0].meta.0, json!({ "changed": ["anomaly_burst_minutes"] }));
}

fn hours(from: u8, until: u8, weekend_rest: bool) -> AccessWatch {
    AccessWatch {
        hours: WorkingHours {
            from,
            until,
            weekend_rest,
        },
        ..AccessWatch::default()
    }
}

fn local_at(text: &str) -> civil::DateTime {
    text.parse().unwrap()
}

#[test]
fn the_working_day_is_seven_to_nineteen_with_the_weekend_at_rest_until_it_is_moved() {
    let kept = WorkingHours::default();
    assert_eq!((kept.from, kept.until, kept.weekend_rest), (7, 19, true));
    assert!(kept.check().is_ok());

    // A Monday: the first hour is in, the last second of the last hour is in, the hour of nineteen is out.
    assert!(!kept.is_after(local_at("2026-12-14T07:00:00")));
    assert!(!kept.is_after(local_at("2026-12-14T18:59:59")));
    assert!(kept.is_after(local_at("2026-12-14T19:00:00")));
    assert!(kept.is_after(local_at("2026-12-14T06:59:59")));
    assert!(kept.is_after(local_at("2026-12-19T10:00:00")));
    assert!(kept.is_after(local_at("2026-12-20T10:00:00")));

    let nine_to_five = WorkingHours {
        from: 9,
        until: 17,
        weekend_rest: true,
    };
    assert!(nine_to_five.is_after(local_at("2026-12-14T08:59:59")));
    assert!(!nine_to_five.is_after(local_at("2026-12-14T09:00:00")));
    assert!(!nine_to_five.is_after(local_at("2026-12-14T16:59:59")));
    assert!(nine_to_five.is_after(local_at("2026-12-14T17:00:00")));

    // Not at rest on the weekend: a Saturday is judged by the hour like any day.
    let open_weekends = WorkingHours {
        weekend_rest: false,
        ..kept
    };
    assert!(!open_weekends.is_after(local_at("2026-12-19T10:00:00")));
    assert!(open_weekends.is_after(local_at("2026-12-19T20:00:00")));
    // Until midnight runs to the end of the day.
    let late = WorkingHours { until: 24, ..kept };
    assert!(!late.is_after(local_at("2026-12-14T23:59:59")));
    assert!(late.is_after(local_at("2026-12-14T06:00:00")));
}

#[test]
fn working_hours_start_before_they_end_and_stay_within_the_day() {
    for good in [(0, 24), (0, 1), (23, 24), (7, 19), (9, 10)] {
        assert!(hours(good.0, good.1, true).hours.check().is_ok(), "{good:?}");
    }
    for bad in [(19, 7), (8, 8), (24, 24), (24, 25), (0, 0), (7, 25), (23, 23), (5, 5)] {
        assert_eq!(
            hours(bad.0, bad.1, true).hours.check(),
            Err(AnomalyRefusal::BadHours),
            "{bad:?}"
        );
        assert_eq!(hours(bad.0, bad.1, true).check(), Err(AnomalyRefusal::BadHours));
    }
    // The numbers are looked at before the hours, and a bad number is not a bad hour.
    let both = AccessWatch {
        thresholds: Thresholds {
            burst_accesses: 1,
            ..Thresholds::default()
        },
        ..hours(19, 7, true)
    };
    assert_eq!(both.check(), Err(AnomalyRefusal::BadThreshold));

    let before = WorkingHours::default();
    assert!(before.changed(&before).is_empty());
    assert_eq!(
        before.changed(&WorkingHours {
            from: 8,
            until: 20,
            weekend_rest: false
        }),
        ["export_hours_from", "export_hours_until", "export_weekend_rest"]
    );
    assert_eq!(
        AccessWatch::default().changed(&hours(9, 19, true)),
        ["export_hours_from"]
    );
}

#[laravel::test(app = create)]
async fn the_working_day_of_the_tenant_decides_what_is_after_hours(app: Application) {
    world(&app).await;
    // A Monday in Jakarta: half past nine in the morning, half past five in the afternoon, and Saturday noon.
    for (who, when) in [
        (DEWI, "2026-12-14T02:30:00Z"),
        (EKO, "2026-12-14T10:30:00Z"),
        (GITA, "2026-12-19T05:00:00Z"),
    ] {
        trail(who, "employee.identity_exported", Some("employee:1"), json!({}), when).await;
    }

    // As the code has it, Monday's half past five is in the day.
    let before = scan("2026-12-14T11:00:00Z").await;
    assert!(by_rule(&before.kept, Rule::AfterHours).is_empty());

    // Nine to five, the weekend working: half past five is out of the day, half past nine is not.
    assert_eq!(save_watch(ANALYST, hours(9, 17, false)).await, Ok(()));
    let after = scan("2026-12-14T11:01:00Z").await;
    assert_eq!(by_rule(&after.kept, Rule::AfterHours), [EKO]);
    // Saturday noon is in the day now that the weekend is not at rest.
    let saturday = scan("2026-12-19T06:00:00Z").await;
    assert!(by_rule(&saturday.kept, Rule::AfterHours).is_empty());
    let entries = audited("analytics.settings_saved").await;
    assert_eq!(
        entries[0].meta.0,
        json!({ "changed": ["export_hours_from", "export_hours_until", "export_weekend_rest"] })
    );
}

#[laravel::test(app = create)]
async fn hours_that_make_no_sense_are_refused_and_change_nothing(app: Application) {
    world(&app).await;

    for (from, until) in [(19, 7), (8, 8), (24, 25), (0, 0)] {
        assert_eq!(
            save_watch(ANALYST, hours(from, until, true)).await,
            Err(AnomalyRefusal::BadHours),
            "{from}-{until}"
        );
    }
    assert_eq!(
        save_watch(AUDITOR, hours(9, 17, true)).await,
        Err(AnomalyRefusal::NotAllowed)
    );
    assert_eq!(watch().await, AccessWatch::default());
    assert!(audited("analytics.settings_saved").await.is_empty());

    // Saved, it reads back; saved again, it writes nothing more.
    assert_eq!(save_watch(ANALYST, hours(8, 20, false)).await, Ok(()));
    assert_eq!(watch().await, hours(8, 20, false));
    assert_eq!(save_watch(ANALYST, hours(8, 20, false)).await, Ok(()));
    assert_eq!(audited("analytics.settings_saved").await.len(), 1);
}

#[laravel::test(app = create)]
async fn what_was_never_set_is_the_codes_and_half_a_pair_of_hours_is_nothing(app: Application) {
    world(&app).await;
    let scope = TenantScope::of(&tenant().await);

    // A row that exists with nothing about watching in it.
    in_tenant("maju-jaya", async || {
        let kept = crate::domains::analytics::Settings::default();
        PostgresSettingsRepository.save(scope, &kept).await.unwrap();
    })
    .await;
    assert_eq!(watch().await, AccessWatch::default());

    // Only the start was written, by hand: the pair is not read, the weekend still stands as it was.
    in_tenant("maju-jaya", async || {
        update!(AnalyticsSetting::query().filter(AnalyticsSetting::tenant_id.eq(scope.id())) {
            export_hours_from: Some(9),
            export_weekend_rest: Some(false),
        })
        .await
        .unwrap();
    })
    .await;
    let read = watch().await.hours;
    assert_eq!((read.from, read.until, read.weekend_rest), (7, 19, false));

    // A pair that is not in order is not read either.
    in_tenant("maju-jaya", async || {
        update!(AnalyticsSetting::query().filter(AnalyticsSetting::tenant_id.eq(scope.id())) {
            export_hours_from: Some(20),
            export_hours_until: Some(6),
        })
        .await
        .unwrap();
    })
    .await;
    let read = watch().await.hours;
    assert_eq!((read.from, read.until), (7, 19));
}

#[laravel::test(app = create)]
async fn what_one_tenant_sets_is_not_what_another_reads(app: Application) {
    world(&app).await;
    let other = other_tenant().await;
    let chosen = AccessWatch {
        thresholds: Thresholds {
            burst_accesses: 11,
            burst_minutes: 3,
            distinct_employees: 12,
            refusals: 4,
        },
        hours: WorkingHours {
            from: 10,
            until: 15,
            weekend_rest: false,
        },
    };

    assert_eq!(save_watch(ANALYST, chosen).await, Ok(()));

    assert_eq!(watch().await, chosen);
    assert_eq!(watch_of(&other, "sentosa").await, AccessWatch::default());

    // And the other way: what the other tenant keeps leaves ours as it was.
    let theirs = hours(6, 22, true);
    in_tenant("sentosa", async || {
        PostgresSettingsRepository
            .save_watch(TenantScope::of(&other), &theirs)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(watch_of(&other, "sentosa").await, theirs);
    assert_eq!(watch().await, chosen);
}

#[laravel::test(app = create)]
async fn high_finding_sends_bell_to_audit_view_holders_only(app: Application) {
    world(&app).await;
    // Dewi, whose account is stopped, looked a minute ago: serious. Eko made thirty openings: not.
    suspends(DEWI).await;
    opens(DEWI, 1, 5).await;
    opens(EKO, 30, 10).await;

    let scanned = scan(NOW).await;
    assert_eq!(by_rule(&scanned.kept, Rule::ShutOut), [DEWI]);
    assert_eq!(by_rule(&scanned.kept, Rule::Burst), [EKO]);

    // Those who hold audit.view were told once of the serious one, and of nothing else.
    for sub in [AUDITOR, NAMELESS, KEEPER] {
        let told = told_to(sub).await;
        assert_eq!(told.len(), 1, "{sub}: {told:?}");
        assert!(told[0].0.contains(Rule::ShutOut.label()), "{sub}: {told:?}");
        assert!(!told[0].1);
    }
    // Not the one it is about, not who may only look at analytics or manage it, not the other.
    for sub in [DEWI, EKO, GITA, OUTSIDER, ANALYST] {
        assert!(told_to(sub).await.is_empty(), "{sub}");
    }

    // Scanning again, a quarter of an hour on, tells nobody twice.
    scan("2026-12-14T03:15:00Z").await;
    assert_eq!(told_to(AUDITOR).await.len(), 1);

    // Whoever holds audit.view is not told of themselves.
    trail(
        KEEPER,
        "employee.identity_exported",
        Some("employee:1"),
        json!({}),
        "2026-12-14T13:00:00Z",
    )
    .await;
    scan("2026-12-14T13:10:00Z").await;
    assert_eq!(told_to(AUDITOR).await.len(), 2);
    assert_eq!(told_to(NAMELESS).await.len(), 2);
    assert_eq!(told_to(KEEPER).await.len(), 1);
}

async fn decide(sub: &str, id: &str, note: &str, dismiss: bool) -> Result<Finding, AnomalyRefusal> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    let command = DecideFinding {
        finding_id: id.to_owned(),
        note: note.to_owned(),
    };
    in_tenant("maju-jaya", async || {
        if dismiss {
            scan_access::dismiss(&ports(), &tenant, &actor, command).await.unwrap()
        } else {
            scan_access::acknowledge(&ports(), &tenant, &actor, command)
                .await
                .unwrap()
        }
    })
    .await
}

async fn audited(action: &str) -> Vec<AuditEvent> {
    let action = action.to_owned();
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq(action))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn acknowledge_and_dismiss_need_a_note_and_audit_manage(app: Application) {
    world(&app).await;
    opens(DEWI, 30, 10).await;
    opens(EKO, 30, 10).await;
    let scanned = scan(NOW).await;
    let (first, second) = (scanned.kept[0].public_id.clone(), scanned.kept[1].public_id.clone());

    // Who may only watch, or only look at analytics, may not deal with it.
    for sub in [AUDITOR, OUTSIDER, ANALYST, DEWI] {
        assert_eq!(
            decide(sub, &first, "Sudah dicek", false).await,
            Err(AnomalyRefusal::NotAllowed),
            "{sub}"
        );
        assert_eq!(
            decide(sub, &first, "Sudah dicek", true).await,
            Err(AnomalyRefusal::NotAllowed),
            "{sub}"
        );
    }
    // A note is needed, and it is not too long; nothing is written meanwhile.
    for blank in ["", "   "] {
        assert_eq!(
            decide(KEEPER, &first, blank, false).await,
            Err(AnomalyRefusal::NoteRequired)
        );
        assert_eq!(
            decide(KEEPER, &first, blank, true).await,
            Err(AnomalyRefusal::NoteRequired)
        );
    }
    let long = "x".repeat(NOTE_LENGTH + 1);
    assert_eq!(
        decide(KEEPER, &first, &long, false).await,
        Err(AnomalyRefusal::NoteTooLong)
    );
    assert_eq!(
        decide(KEEPER, "no-such-finding", "Sudah dicek", false).await,
        Err(AnomalyRefusal::NotFound)
    );
    assert!(kept().await.iter().all(|row| row.status == "open"));
    assert!(audited("analytics.anomaly_acknowledged").await.is_empty());

    // The audit entry is written with the change, or neither is.
    break_audit("maju-jaya", true);
    let broken = {
        let (actor, tenant) = (user(KEEPER).await, tenant().await);
        let command = DecideFinding {
            finding_id: first.clone(),
            note: "Sudah dicek".to_owned(),
        };
        in_tenant("maju-jaya", async || {
            scan_access::acknowledge(&ports(), &tenant, &actor, command).await
        })
        .await
    };
    break_audit("maju-jaya", false);
    assert!(broken.is_err());
    assert!(kept().await.iter().all(|row| row.status == "open"));

    // The one who may, with a note, deals with it once.
    let done = decide(KEEPER, &first, "  Sudah dikonfirmasi ke atasan  ", false)
        .await
        .unwrap();
    assert_eq!(done.status, Status::Acknowledged);
    assert_eq!(
        (done.handled_by_sub.as_deref(), done.note.as_deref()),
        (Some(KEEPER), Some("Sudah dikonfirmasi ke atasan"))
    );
    assert!(done.handled_at.is_some());
    let entries = audited("analytics.anomaly_acknowledged").await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].actor_sub.as_deref(), Some(KEEPER));
    assert_eq!(entries[0].meta.0, json!({ "finding": first, "rule": "burst" }));
    assert!(!entries[0].meta.0.to_string().contains("atasan"));

    // Not twice, and not the other way after.
    assert_eq!(
        decide(KEEPER, &first, "Lagi", false).await,
        Err(AnomalyRefusal::AlreadyDecided)
    );
    assert_eq!(
        decide(KEEPER, &first, "Lagi", true).await,
        Err(AnomalyRefusal::AlreadyDecided)
    );
    assert_eq!(audited("analytics.anomaly_acknowledged").await.len(), 1);
    assert!(audited("analytics.anomaly_dismissed").await.is_empty());

    let dismissed = decide(KEEPER, &second, "Pekerjaan rutin akhir bulan", true)
        .await
        .unwrap();
    assert_eq!(dismissed.status, Status::Dismissed);
    assert_eq!(audited("analytics.anomaly_dismissed").await.len(), 1);

    // The ones who watch see how each stands.
    let all = found(AUDITOR).await.unwrap();
    assert_eq!(all.len(), 2);
    let statuses: Vec<Status> = all.iter().map(|finding| finding.status).collect();
    assert!(statuses.contains(&Status::Acknowledged) && statuses.contains(&Status::Dismissed));
    let only_open = {
        let (actor, tenant) = (user(AUDITOR).await, tenant().await);
        in_tenant("maju-jaya", async || {
            scan_access::findings(&ports(), &tenant, &actor, Some(Status::Open))
                .await
                .unwrap()
                .unwrap()
        })
        .await
    };
    assert!(only_open.is_empty());
    // And not those who do not.
    for sub in [OUTSIDER, ANALYST, DEWI] {
        assert_eq!(found(sub).await, Err(AnomalyRefusal::NotAllowed), "{sub}");
    }
}

#[laravel::test(app = create)]
async fn isolation(app: Application) {
    world(&app).await;
    let other = other_tenant().await;
    let mine = tenant().await;
    // Another tenant's rows share the table: thirty openings by Dewi, and a finding of theirs.
    in_tenant("maju-jaya", async || {
        for i in 0..30 {
            create!(AuditEvent {
                tenant_id: other.id,
                actor_sub: Some(DEWI.to_owned()),
                action: "employee.identity_viewed".to_owned(),
                subject: Some(format!("employee:{}", i + 1)),
                meta: Json(json!({})),
                created_at: base() - (300 - i).seconds(),
            })
            .await
            .unwrap();
        }
        create!(AnalyticsAnomalyFinding {
            tenant_id: other.id,
            public_id: "finding-of-another-tenant".to_owned(),
            rule: "burst".to_owned(),
            actor_sub: DEWI.to_owned(),
            window_start: base(),
            window_end: base(),
            count: 30,
            severity: "high".to_owned(),
            evidence: Json(vec![1]),
            status: "open".to_owned(),
        })
        .await
        .unwrap();
    })
    .await;

    // Nothing of it is looked at, listed, or dealt with here.
    let scanned = scan(NOW).await;
    assert_eq!((scanned.examined, scanned.detected), (0, 0));
    assert!(found(AUDITOR).await.unwrap().is_empty());
    assert_eq!(
        decide(KEEPER, "finding-of-another-tenant", "Sudah dicek", false).await,
        Err(AnomalyRefusal::NotFound)
    );
    let theirs = in_tenant("maju-jaya", async || {
        AnalyticsAnomalyFinding::query()
            .filter(AnalyticsAnomalyFinding::tenant_id.eq(other.id))
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!((theirs.len(), theirs[0].status.as_str()), (1, "open"));

    // A finding of the same rule, person and window under another tenant does not make this one a repeat:
    // Eko's thirty openings begin at ten to three, in the hour of two.
    let same_window = in_tenant("maju-jaya", async || {
        create!(AnalyticsAnomalyFinding {
            tenant_id: other.id,
            public_id: "another-with-eko".to_owned(),
            rule: "burst".to_owned(),
            actor_sub: EKO.to_owned(),
            window_start: at("2026-12-14T02:00:00Z"),
            window_end: at("2026-12-14T02:59:00Z"),
            count: 30,
            severity: "medium".to_owned(),
            evidence: Json(vec![1]),
            status: "open".to_owned(),
        })
        .await
        .is_ok()
    })
    .await;
    assert!(same_window);

    // And what is found here is kept under this tenant, beside theirs.
    opens(EKO, 30, 10).await;
    let here = scan(NOW).await;
    assert_eq!(here.kept.len(), 1);
    assert_eq!(here.kept[0].window_start, at("2026-12-14T02:00:00Z"));
    let all = kept().await;
    assert_eq!(all.iter().filter(|row| row.tenant_id == mine.id).count(), 1);
    assert_eq!(all.iter().filter(|row| row.tenant_id == other.id).count(), 2);
}

// The queue and the schedule.

#[laravel::test(app = create)]
async fn scan_access_is_on_the_schedule_and_queues_one_job_per_tenant_with_names_only(app: Application) {
    world(&app).await;
    let listed = app.command("schedule:list").await;
    listed
        .assert_successful()
        .assert_output_contains("analytics:scan-access");
    // Every quarter of an hour, on the line of the scan and not of some other task.
    let line = listed
        .output()
        .lines()
        .find(|line| line.contains("analytics:scan-access"))
        .expect("a line for the scan");
    assert!(line.contains("*/15"), "{line}");
    let queued = queue::fake();

    let (count, failed) = in_tenant("maju-jaya", async || queue_scans(&ports(), base()).await.unwrap()).await;

    assert!(!failed);
    assert!(count >= 1);
    let carried: Arc<Mutex<Vec<ScanTenantJob>>> = Arc::default();
    let seen = carried.clone();
    queued.assert_pushed_where::<ScanTenantJob>(move |job| {
        seen.lock().unwrap().push((**job).clone());
        true
    });
    let jobs = carried.lock().unwrap().clone();
    assert_eq!(jobs.len() as u32, count);
    let mine = jobs
        .iter()
        .find(|job| job.tenant_public_id == tenant_id("maju-jaya"))
        .expect("a job for the tenant");
    assert!(!mine.correlation_id.is_empty());
    assert_eq!(
        mine.idempotency_key,
        format!("scan:{}:{}", tenant_id("maju-jaya"), base().as_second() / 900)
    );
    // There is no place in a job to say what to look at, or in whose view.
    let text = serde_json::to_string(mine).unwrap();
    assert!(
        !text.contains("actor") && !text.contains("window") && !text.contains("threshold"),
        "{text}"
    );
    // The next quarter of an hour is another key.
    let next = ScanTenantJob::new(&tenant().await, base() + 15.minutes());
    assert_ne!(next.idempotency_key, mine.idempotency_key);
}

#[laravel::test(app = create)]
async fn the_job_derives_the_tenant_and_the_window_itself(app: Application) {
    world(&app).await;
    opens(DEWI, 30, 10).await;
    let job = ScanTenantJob::new(&tenant().await, base());

    job.handle().await.unwrap();

    assert_eq!(kept().await.len(), 1);
    // Again, as when the queue tries it twice: still one.
    ScanTenantJob::new(&tenant().await, base()).handle().await.unwrap();
    assert_eq!(kept().await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_stopped_account_counts_for_exactly_the_recent_half_hour(app: Application) {
    world(&app).await;
    suspends(DEWI).await;
    let_out(EKO).await;
    // Dewi looked exactly half an hour before the scan, Eko a minute earlier than that.
    trail(
        DEWI,
        "employee.identity_viewed",
        Some("employee:1"),
        json!({}),
        "2026-12-14T02:30:00Z",
    )
    .await;
    trail(
        EKO,
        "employee.identity_viewed",
        Some("employee:1"),
        json!({}),
        "2026-12-14T02:29:00Z",
    )
    .await;

    let scanned = scan(NOW).await;

    assert_eq!(by_rule(&scanned.kept, Rule::ShutOut), [DEWI]);
}

#[laravel::test(app = create)]
async fn a_scan_reads_the_window_of_its_own_tenant_whatever_the_trail_of_another_holds(app: Application) {
    world(&app).await;
    let other_id = other_tenant().await.id;
    let row = |action: &str, when: Timestamp| {
        let action = action.to_owned();
        async move {
            in_tenant("maju-jaya", async || {
                create!(AuditEvent {
                    tenant_id: other_id,
                    actor_sub: Some(EKO.to_owned()),
                    action,
                    meta: Json(json!({})),
                    created_at: when,
                })
                .await
                .unwrap();
            })
            .await;
        }
    };
    // The first file Eko ever took was taken in the other tenant, long ago and before any row of this one.
    row("employee.exported", base() - (24 * 20).hours()).await;
    // Here, in the window: a burst and the first export Eko made here.
    trail(EKO, "employee.exported", None, json!({}), "2026-12-14T02:00:00Z").await;
    opens(EKO, 30, 10).await;
    // After all of it, a row of the other tenant that is older than the window: its id is the highest.
    row("employee.identity_viewed", base() - (24 * 3).hours()).await;

    let scanned = scan(NOW).await;

    assert_eq!(by_rule(&scanned.kept, Rule::Burst), [EKO]);
    assert_eq!(by_rule(&scanned.kept, Rule::FirstExport), [EKO]);
}

#[laravel::test(app = create)]
async fn the_window_is_closed_at_its_start_and_open_at_its_end(app: Application) {
    world(&app).await;
    let from = at(NOW) - 25.hours();
    // Dewi: thirty openings, the first at the very start of the window. Eko: thirty, the last at the very
    // end, which is not in it. Gita: thirty, all of them before it begins.
    let mut written = Vec::new();
    for i in 0..30 {
        written.push((DEWI, from + i.seconds()));
        written.push((EKO, at(NOW) - (29 - i).seconds()));
        written.push((GITA, from - (60 - i).seconds()));
    }
    for (by, when) in written {
        trail(
            by,
            "employee.identity_viewed",
            Some("employee:1"),
            json!({}),
            &when.to_string(),
        )
        .await;
    }

    let scanned = scan(NOW).await;

    assert_eq!(by_rule(&scanned.kept, Rule::Burst), [DEWI]);
    assert_eq!(scanned.examined, 59);
}

#[laravel::test(app = create)]
async fn a_file_that_is_not_sensitive_is_not_after_hours_whatever_the_clock(app: Application) {
    world(&app).await;
    // A Saturday morning, and the file is the attendance recap, which is none of the sensitive ones.
    trail(
        DEWI,
        "attendance.recap_exported",
        None,
        json!({}),
        "2026-12-19T03:00:00Z",
    )
    .await;

    let scanned = scan("2026-12-19T04:00:00Z").await;

    assert_eq!(scanned.examined, 1);
    assert!(by_rule(&scanned.kept, Rule::AfterHours).is_empty());
}

#[laravel::test(app = create)]
async fn a_finding_is_decided_once_and_only_within_its_own_tenant(app: Application) {
    world(&app).await;
    opens(EKO, 30, 10).await;
    scan(NOW).await;
    let (mine, other) = (TenantScope::of(&tenant().await), TenantScope::of(&other_tenant().await));
    let id = kept().await[0].id;

    let (from_another, first, again) = in_tenant("maju-jaya", async || {
        let wired = ports();
        let decide = |scope: TenantScope| {
            wired
                .anomalies()
                .decide(scope, id, Status::Acknowledged, KEEPER, "Sudah dicek", at(NOW))
        };
        (
            decide(other).await.unwrap(),
            decide(mine).await.unwrap(),
            decide(mine).await.unwrap(),
        )
    })
    .await;

    assert!(!from_another, "another tenant decided this finding");
    assert!(first);
    assert!(!again, "a finding was decided twice");
}
