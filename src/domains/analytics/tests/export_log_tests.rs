//! The log of exports: the gated files and the ones the domains hand out on their own, in one list,
//! with who, when, what for and which run, and the ones with sensitive rows that did not go through
//! the gate marked as such. Another tenant's lines are not there.

use laravel::db::Json;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::audience_tests::user;
use super::run_tests::december;
use crate::domains::analytics::domain::export_log::{Entry, Kind, Log, LogRefusal, Query, Source};
use crate::domains::analytics::domain::repositories::{AuditReader as _, RunRepository as _};
use crate::domains::analytics::domain::taxonomy::{Category, classify};
use crate::domains::analytics::infrastructure::postgres_audit_reader::PostgresAuditReader;
use crate::domains::analytics::infrastructure::postgres_run_repository::PostgresRunRepository;
use crate::domains::analytics::infrastructure::records::AnalyticsExportRequest;
use crate::domains::analytics::{NewRun, RunKind, ports, read_export_log};
use crate::shared::audit::{self, AuditEvent};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, joins, tenant};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const WATCHER: &str = "sub-budi";
const OUTSIDER: &str = "sub-tamu";

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

async fn staff(app: &Application, platform: &sso_sas::testing::FakePlatform) {
    joins(platform, OUTSIDER, "Tamu");
    Person::with(app, platform, WATCHER, &[permission::AUDIT_VIEW]).await;
    Person::with(app, platform, OUTSIDER, &[permission::ANALYTICS_VIEW]).await;
}

async fn other_tenant() -> Tenant {
    match Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
        .await
        .unwrap()
    {
        Some(found) => found,
        None => create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "sentosa",
        })
        .await
        .unwrap(),
    }
}

/// A line of the trail, as the tenant's domains write one: who, what, about what, and when.
async fn trail(
    tenant: &Tenant,
    by: Option<&str>,
    action: &str,
    subject: &str,
    purpose: Option<&str>,
    meta: Value,
    when: &str,
) {
    create!(AuditEvent {
        tenant_id: tenant.id,
        actor_sub: by.map(str::to_owned),
        action: action.to_owned(),
        subject: Some(subject.to_owned()),
        meta: Json(meta),
        purpose: purpose.map(str::to_owned),
        created_at: at(when),
    })
    .await
    .unwrap();
}

/// A request for an export, as the identity flow or the report gate writes it.
#[allow(clippy::too_many_arguments)]
async fn request(
    tenant: &Tenant,
    kind: &str,
    by: &str,
    purpose: &str,
    decision: &str,
    decided_by: Option<&str>,
    run: Option<u64>,
    when: &str,
) {
    create!(AnalyticsExportRequest {
        tenant_id: tenant.id,
        requested_by_sub: by.to_owned(),
        purpose: purpose.to_owned(),
        format: "csv".to_owned(),
        decision: decision.to_owned(),
        decided_by_sub: decided_by.map(str::to_owned),
        kind: kind.to_owned(),
        report_run_id: run,
        classification: run.map(|_| "sensitive".to_owned()),
        watermark: run.map(|_| "tanda".to_owned()),
        created_at: at(when),
        updated_at: at(when),
    })
    .await
    .unwrap();
}

async fn a_run(tenant: &Tenant) -> (u64, String) {
    let run = PostgresRunRepository
        .create(
            TenantScope::of(tenant),
            NewRun {
                definition_id: 1,
                report_version: 1,
                dataset: "payroll.person_figures".to_owned(),
                kind: RunKind::Run,
                requested_by_sub: "sub-sari".to_owned(),
                params: december(),
                purpose: None,
                correlation_id: "k8".to_owned(),
                outcome: None,
            },
        )
        .await
        .unwrap();

    (run.id, run.public_id)
}

struct Seen {
    run_public_id: String,
}

/// Seven lines of this tenant that belong in the log, a few that do not, and a few of another tenant.
async fn seed() -> Seen {
    let maju = tenant().await;
    let sentosa = other_tenant().await;
    in_tenant("maju-jaya", async || {
        let (run, run_public_id) = a_run(&maju).await;
        request(
            &maju,
            "identity",
            "sub-sari",
            "Audit BPJS",
            "approved",
            Some("sub-dewi"),
            None,
            "2026-12-14T01:00:00Z",
        )
        .await;
        request(
            &maju,
            "report",
            "sub-sari",
            "Rapat direksi",
            "pending",
            None,
            Some(run),
            "2026-12-14T05:30:00Z",
        )
        .await;
        trail(
            &maju,
            Some("sub-dewi"),
            "employee.exported",
            "employees",
            None,
            json!({ "format": "csv", "count": 12, "purpose": "Rekap bulanan", "filters": { "department": "RAHASIA-DEPT" } }),
            "2026-12-14T03:00:00Z",
        )
        .await;
        trail(
            &maju,
            Some("sub-eko"),
            "payroll.exported",
            "payroll:2026-12",
            None,
            json!({ "rows": 40 }),
            "2026-12-14T04:00:00Z",
        )
        .await;
        trail(
            &maju,
            Some("sub-sari"),
            "attendance.recap_exported",
            "attendance:recap",
            Some("Penilaian"),
            json!({ "rows": "banyak", "purpose": "yang lain" }),
            "2026-12-14T05:00:00Z",
        )
        .await;
        trail(
            &maju,
            Some("sub-sari"),
            "analytics.report_export_downloaded",
            "analytics_export:1",
            None,
            json!({ "run_id": run_public_id, "rows": 2, "purpose": "Rapat direksi", "class": "sensitive" }),
            "2026-12-14T06:00:00Z",
        )
        .await;
        trail(
            &maju,
            Some("sub-sari"),
            "employee.identity_exported",
            "export:1",
            None,
            json!({ "format": "csv", "count": 3 }),
            "2026-12-14T07:00:00Z",
        )
        .await;
        // Not an export: seen, approved, changed.
        for (action, subject) in [
            ("payroll.payslip_viewed", "payroll:2026-12"),
            ("leave.approved", "leave:3"),
            ("employee.created", "employee:9"),
        ] {
            trail(
                &maju,
                Some("sub-dewi"),
                action,
                subject,
                None,
                json!({}),
                "2026-12-14T08:00:00Z",
            )
            .await;
        }
        // An action no one classified is not an export.
        trail(
            &maju,
            Some("sub-dewi"),
            "nowhere.exported",
            "x",
            None,
            json!({}),
            "2026-12-14T08:30:00Z",
        )
        .await;

        // Another tenant, in the same database.
        let (foreign_run, _) = a_run(&sentosa).await;
        request(
            &sentosa,
            "report",
            "sub-sari",
            "Rahasia Sentosa",
            "approved",
            Some("sub-dewi"),
            Some(foreign_run),
            "2026-12-14T09:00:00Z",
        )
        .await;
        request(
            &sentosa,
            "identity",
            "sub-sari",
            "Identitas Sentosa",
            "pending",
            None,
            None,
            "2026-12-14T09:30:00Z",
        )
        .await;
        trail(
            &sentosa,
            Some("sub-sari"),
            "payroll.exported",
            "payroll:2026-12",
            Some("Rahasia Sentosa"),
            json!({ "rows": 987654 }),
            "2026-12-14T10:00:00Z",
        )
        .await;

        Seen { run_public_id }
    })
    .await
}

async fn read_as(sub: &str, query: Query) -> Result<Log, LogRefusal> {
    let actor = user(sub).await;
    let tenant = tenant().await;
    in_tenant("maju-jaya", async || {
        read_export_log::read(&ports(), &tenant, &actor, query).await.unwrap()
    })
    .await
}

fn find<'a>(log: &'a Log, action: &str) -> &'a Entry {
    log.entries
        .iter()
        .find(|entry| entry.action.as_deref() == Some(action))
        .unwrap_or_else(|| panic!("{action} is not in the log"))
}

#[laravel::test(app = create)]
async fn export_log_lists_identity_and_report_and_domain_exports_together_with_who_when_purpose_run_id(
    app: Application,
) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let seen = seed().await;

    let log = read_as(WATCHER, Query::default()).await.unwrap();

    // Two requests and five files taken; nothing else, and nothing of the other tenant.
    assert_eq!(log.entries.len(), 7, "{:#?}", log.entries);
    let times: Vec<Timestamp> = log.entries.iter().map(|entry| entry.at).collect();
    let mut newest_first = times.clone();
    newest_first.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(times, newest_first);

    let requests: Vec<&Entry> = log
        .entries
        .iter()
        .filter(|entry| entry.source == Source::Request)
        .collect();
    assert_eq!(requests.len(), 2);
    let identity = requests.iter().find(|entry| entry.kind == Kind::Identity).unwrap();
    assert_eq!(identity.by_sub.as_deref(), Some("sub-sari"));
    assert_eq!(identity.purpose.as_deref(), Some("Audit BPJS"));
    assert_eq!(identity.decision.as_deref(), Some("approved"));
    assert_eq!(identity.decided_by_sub.as_deref(), Some("sub-dewi"));
    assert_eq!(identity.at, at("2026-12-14T01:00:00Z"));
    assert_eq!(identity.run_id, None);
    assert_eq!(identity.downloads, Some(0));
    assert!(!identity.ungated);
    let report = requests.iter().find(|entry| entry.kind == Kind::Report).unwrap();
    assert_eq!(report.by_sub.as_deref(), Some("sub-sari"));
    assert_eq!(report.purpose.as_deref(), Some("Rapat direksi"));
    assert_eq!(report.decision.as_deref(), Some("pending"));
    assert_eq!(report.class.as_deref(), Some("sensitive"));
    // The run is named by the id people know it by, not by the tenant's own number.
    assert_eq!(report.run_id.as_deref(), Some(seen.run_public_id.as_str()));
    assert!(!report.ungated);

    // A domain's own export: who, when, what for (from what the domain wrote), how many.
    let employees = find(&log, "employee.exported");
    assert_eq!(employees.kind, Kind::Domain);
    assert_eq!(employees.source, Source::Trail);
    assert_eq!(employees.by_sub.as_deref(), Some("sub-dewi"));
    assert_eq!(employees.at, at("2026-12-14T03:00:00Z"));
    assert_eq!(employees.purpose.as_deref(), Some("Rekap bulanan"));
    assert_eq!(employees.rows, Some(12));
    assert_eq!(employees.subject.as_deref(), Some("employees"));
    assert_eq!(employees.label, "Data karyawan diekspor");
    // A domain that says nothing of the purpose leaves it empty.
    let payroll = find(&log, "payroll.exported");
    assert_eq!(payroll.purpose, None);
    assert_eq!(payroll.rows, Some(40));
    assert_eq!(payroll.by_sub.as_deref(), Some("sub-eko"));
    // The column says what the access was for, and wins over what the meta says; a count that is not a
    // number is not made one.
    let recap = find(&log, "attendance.recap_exported");
    assert_eq!(recap.purpose.as_deref(), Some("Penilaian"));
    assert_eq!(recap.rows, None);

    // The file of a report that was taken: the run it is of, how many rows, what for.
    let taken = find(&log, "analytics.report_export_downloaded");
    assert_eq!(taken.kind, Kind::Report);
    assert_eq!(taken.run_id.as_deref(), Some(seen.run_public_id.as_str()));
    assert_eq!(taken.rows, Some(2));
    assert_eq!(taken.purpose.as_deref(), Some("Rapat direksi"));
    assert_eq!(taken.by_sub.as_deref(), Some("sub-sari"));
    assert_eq!(find(&log, "employee.identity_exported").kind, Kind::Identity);

    // Every taken line is of the export category, whatever the log says it is called.
    for entry in log.entries.iter().filter(|entry| entry.source == Source::Trail) {
        let action = entry.action.as_deref().unwrap();
        assert_eq!(classify(action).unwrap().category, Category::Export, "{action}");
    }
    // The log holds who, when, what for and which run: not the filters, and not another tenant.
    let shown = format!("{log:?}");
    assert!(!shown.contains("RAHASIA-DEPT"));
    assert!(!shown.contains("Sentosa"));
    assert!(!shown.contains("987654"));
}

#[laravel::test(app = create)]
async fn ungated_sensitive_domain_exports_are_flagged(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    seed().await;
    let maju = tenant().await;
    in_tenant("maju-jaya", async || {
        for (action, subject) in [
            ("payroll.withholding_exported", "payroll:withholding:2026"),
            ("performance.report_exported", "performance"),
            ("earned_wage.exposure_exported", "earned_wage:exposure"),
            ("lms.report_exported", "lms:report"),
            ("payroll.cutoff_exported", "payroll:2026-12"),
        ] {
            trail(
                &maju,
                Some("sub-eko"),
                action,
                subject,
                None,
                json!({ "rows": 5 }),
                "2026-12-14T11:00:00Z",
            )
            .await;
        }
    })
    .await;

    let log = read_as(WATCHER, Query::default()).await.unwrap();

    let flagged: Vec<&str> = {
        let mut names: Vec<&str> = log
            .entries
            .iter()
            .filter(|entry| entry.ungated)
            .filter_map(|entry| entry.action.as_deref())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        flagged,
        [
            "earned_wage.exposure_exported",
            "employee.exported",
            "payroll.exported",
            "payroll.withholding_exported",
            "performance.report_exported",
        ]
    );
    assert_eq!(log.ungated, flagged.len());
    // What went through its gate is not a finding, and nor is an export whose rows are not sensitive.
    for clean in [
        "employee.identity_exported",
        "analytics.report_export_downloaded",
        "attendance.recap_exported",
        "lms.report_exported",
        "payroll.cutoff_exported",
    ] {
        assert!(!find(&log, clean).ungated, "{clean}");
    }
    // A request is the gate itself.
    assert!(
        log.entries
            .iter()
            .filter(|entry| entry.source == Source::Request)
            .all(|entry| !entry.ungated)
    );
}

#[laravel::test(app = create)]
async fn only_those_who_watch_the_trail_read_the_log(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    seed().await;

    assert_eq!(
        read_as(OUTSIDER, Query::default()).await.unwrap_err(),
        LogRefusal::NotAllowed
    );
    assert!(!LogRefusal::NotAllowed.message().is_empty());
    assert!(read_as(WATCHER, Query::default()).await.is_ok());
}

#[laravel::test(app = create)]
async fn isolation(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    seed().await;
    let maju = tenant().await;
    let sentosa = other_tenant().await;
    let everything = Query {
        limit: 500,
        ..Query::default()
    };

    in_tenant("maju-jaya", async || {
        let reader = PostgresAuditReader;
        let actions = [
            "employee.exported",
            "payroll.exported",
            "analytics.report_export_downloaded",
        ];

        // Each tenant reads what is its own, in a database that holds both.
        let ours = reader.requests(TenantScope::of(&maju), &everything).await.unwrap();
        let theirs = reader.requests(TenantScope::of(&sentosa), &everything).await.unwrap();
        assert_eq!(ours.len(), 2);
        assert_eq!(theirs.len(), 2);
        assert!(ours.iter().all(|row| !row.purpose.contains("Sentosa")));
        assert!(theirs.iter().all(|row| row.purpose.contains("Sentosa")));
        // The run a request names is looked up in the tenant's own runs.
        assert!(
            theirs
                .iter()
                .filter_map(|row| row.run_id.as_ref())
                .all(|id| ours.iter().all(|mine| mine.run_id.as_ref() != Some(id)))
        );

        let ours = reader
            .taken(TenantScope::of(&maju), &actions, &everything)
            .await
            .unwrap();
        let theirs = reader
            .taken(TenantScope::of(&sentosa), &actions, &everything)
            .await
            .unwrap();
        assert_eq!(ours.len(), 3);
        assert_eq!(theirs.len(), 1);
        assert_eq!(theirs[0].purpose.as_deref(), Some("Rahasia Sentosa"));
        assert!(ours.iter().all(|row| row.purpose.as_deref() != Some("Rahasia Sentosa")));
    })
    .await;

    // The use case reads for the tenant it is given, and for no other.
    let log = read_as(WATCHER, Query::default()).await.unwrap();
    assert!(
        log.entries
            .iter()
            .all(|entry| entry.purpose.as_deref() != Some("Rahasia Sentosa"))
    );
    let foreign_watcher = user(WATCHER).await;
    let refused = in_tenant("maju-jaya", async || {
        read_export_log::read(&ports(), &sentosa, &foreign_watcher, Query::default())
            .await
            .unwrap()
    })
    .await;
    // The watcher holds nothing in the other tenant, so the other tenant's log is not theirs to read.
    assert_eq!(refused.unwrap_err(), LogRefusal::NotAllowed);
}

/// A request that names a run the tenant does not have, as bad data could, is told nothing of it:
/// the run is looked up among the tenant's own.
#[laravel::test(app = create)]
async fn a_request_that_names_another_tenants_run_names_no_run(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let maju = tenant().await;
    let sentosa = other_tenant().await;

    in_tenant("maju-jaya", async || {
        let (foreign, public_id) = a_run(&sentosa).await;
        let (own, own_public_id) = a_run(&maju).await;
        request(
            &maju,
            "report",
            "sub-sari",
            "Salah alamat",
            "approved",
            Some("sub-dewi"),
            Some(foreign),
            "2026-12-14T01:00:00Z",
        )
        .await;
        request(
            &maju,
            "report",
            "sub-sari",
            "Sendiri",
            "approved",
            Some("sub-dewi"),
            Some(own),
            "2026-12-14T02:00:00Z",
        )
        .await;

        let rows = PostgresAuditReader
            .requests(TenantScope::of(&maju), &Query::default())
            .await
            .unwrap();
        let named: Vec<(&str, Option<&str>)> = rows
            .iter()
            .map(|row| (row.purpose.as_str(), row.run_id.as_deref()))
            .collect();
        assert_eq!(
            named,
            [("Sendiri", Some(own_public_id.as_str())), ("Salah alamat", None)]
        );
        assert!(!format!("{rows:?}").contains(&public_id));
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_log_is_newest_first_and_can_be_narrowed_by_person_period_and_size(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    seed().await;

    let newest = read_as(
        WATCHER,
        Query {
            limit: 3,
            ..Query::default()
        },
    )
    .await
    .unwrap();
    let all = read_as(WATCHER, Query::default()).await.unwrap();
    assert_eq!(newest.entries.len(), 3);
    assert_eq!(newest.entries, all.entries[..3]);
    // At least one, never more than the cap, whatever is asked.
    assert_eq!(
        read_as(
            WATCHER,
            Query {
                limit: 0,
                ..Query::default()
            }
        )
        .await
        .unwrap()
        .entries
        .len(),
        1
    );

    // One person's files, of both sources.
    let sari = read_as(
        WATCHER,
        Query {
            by_sub: Some("sub-sari".to_owned()),
            ..Query::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(sari.entries.len(), 5);
    assert!(
        sari.entries
            .iter()
            .all(|entry| entry.by_sub.as_deref() == Some("sub-sari"))
    );
    let eko = read_as(
        WATCHER,
        Query {
            by_sub: Some("sub-eko".to_owned()),
            ..Query::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(eko.entries.len(), 1);
    assert_eq!(eko.entries[0].action.as_deref(), Some("payroll.exported"));

    // A period, both ends included: the first request and the last file of the morning.
    let day = read_as(
        WATCHER,
        Query {
            from: Some(at("2026-12-14T01:00:00Z")),
            until: Some(at("2026-12-14T04:00:00Z")),
            ..Query::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(day.entries.len(), 3);
    assert_eq!(day.entries.last().unwrap().at, at("2026-12-14T01:00:00Z"));
    assert_eq!(day.entries.first().unwrap().at, at("2026-12-14T04:00:00Z"));
    let none = read_as(
        WATCHER,
        Query {
            from: Some(at("2027-01-01T00:00:00Z")),
            ..Query::default()
        },
    )
    .await
    .unwrap();
    assert!(none.entries.is_empty());
    assert_eq!(none.ungated, 0);
}

#[laravel::test(app = create)]
async fn record_access_writes_category_access_and_purpose(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    staff(&app, &platform).await;
    let actor = user(WATCHER).await;
    let maju = tenant().await;

    let rows = in_tenant("maju-jaya", async || {
        audit::record_access(
            &maju,
            Some(&actor),
            "employee.identity_viewed",
            "employee:7",
            Some("  Verifikasi BPJS  "),
            json!({ "fields": ["nik"] }),
        )
        .await
        .unwrap();
        AuditEvent::query()
            .filter(AuditEvent::tenant_id.eq(maju.id))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await;

    let written = rows.last().unwrap();
    assert_eq!(written.action, "employee.identity_viewed");
    assert_eq!(written.purpose.as_deref(), Some("Verifikasi BPJS"));
    assert_eq!(written.subject.as_deref(), Some("employee:7"));
    assert_eq!(written.actor_sub.as_deref(), Some(WATCHER));
    assert_eq!(*written.meta, json!({ "fields": ["nik"] }));
    assert!(written.correlation_id.is_some());
    // What it wrote is an access, to the object it names.
    assert_eq!(classify(&written.action).unwrap().category, Category::Access);
    let object = crate::domains::analytics::domain::taxonomy::object_of(written.subject.as_deref().unwrap()).unwrap();
    assert_eq!((object.kind.as_str(), object.id), ("employee", 7));
}
