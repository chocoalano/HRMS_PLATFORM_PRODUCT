//! Keeping the trail: notes beside a row that was wrong, how long each kind is kept (never under five
//! years), legal holds, and the report of what is past its time. The application counts what could be
//! disposed of and never removes a row; the tables that are evidence refuse to be changed.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::audience_tests::user;
use super::trail_tests::{AUDITOR, KEEPER, OUTSIDER, at, other_tenant, row, staff};
use crate::domains::analytics::application::ports::{Journal, Ports};
use crate::domains::analytics::delivery::http::responses::audit_status;
use crate::domains::analytics::domain::governance::{
    AuditRefusal, Correction, CorrectionKind, DisposableReport, Hold, HoldScope, MAX_RETENTION_YEARS,
    MIN_RETENTION_YEARS, NewHold,
};
use crate::domains::analytics::domain::repositories::{AuditReader as _, GovernanceRepository as _};
use crate::domains::analytics::domain::taxonomy::{Category, Object};
use crate::domains::analytics::domain::trail::TrailFilter;
use crate::domains::analytics::infrastructure::audiences::ReaderAudiences;
use crate::domains::analytics::infrastructure::bell_team::BellTeam;
use crate::domains::analytics::infrastructure::feeds::SourceFeeds;
use crate::domains::analytics::infrastructure::permission_holders::PermissionHolders;
use crate::domains::analytics::infrastructure::platform_accounts::PlatformAccounts;
use crate::domains::analytics::infrastructure::postgres_anomaly_repository::PostgresAnomalyRepository;
use crate::domains::analytics::infrastructure::postgres_audit_reader::PostgresAuditReader;
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::infrastructure::postgres_governance_repository::PostgresGovernanceRepository;
use crate::domains::analytics::infrastructure::postgres_grant_repository::PostgresGrantRepository;
use crate::domains::analytics::infrastructure::postgres_report_repository::PostgresReportRepository;
use crate::domains::analytics::infrastructure::postgres_run_repository::PostgresRunRepository;
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::infrastructure::records::{AuditCorrection, AuditLegalHold, AuditRetentionRule};
use crate::domains::analytics::infrastructure::run_files::SealedOutputs;
use crate::domains::analytics::infrastructure::tenant_journal::TenantJournal;
use crate::domains::analytics::infrastructure::viewers::ReaderViewers;
use crate::domains::analytics::{
    AuditEntry, Correct, PlaceHold, ReleaseHold, SetRetention, govern_audit, ports, read_trail,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant, platform};

/// The tenant's journal, whose audit trail can be made to fail.
struct Journaling {
    fails: AtomicBool,
}

impl Journal for Journaling {
    async fn audit(&self, tenant: &Tenant, actor: &User, entry: AuditEntry) -> laravel::Result<()> {
        if self.fails.load(Ordering::SeqCst) {
            return Err(laravel::Error::msg("the audit trail cannot be written"));
        }

        TenantJournal.audit(tenant, actor, entry).await
    }

    async fn publish(
        &self,
        tenant: &Tenant,
        actor: &User,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> laravel::Result<()> {
        TenantJournal.publish(tenant, actor, name, subject, payload).await
    }
}

struct Wired {
    certifications: PostgresCertificationRepository,
    settings: PostgresSettingsRepository,
    reports: PostgresReportRepository,
    runs: PostgresRunRepository,
    outputs: SealedOutputs,
    accounts: PlatformAccounts,
    journal: Journaling,
    holders: PermissionHolders,
    audiences: ReaderAudiences,
    feeds: SourceFeeds,
    grants: PostgresGrantRepository,
    team: BellTeam,
    trail: PostgresAuditReader,
    governance: PostgresGovernanceRepository,
    viewers: ReaderViewers,
    anomalies: PostgresAnomalyRepository,
}

impl Ports for Wired {
    type Certifications = PostgresCertificationRepository;
    type Settings = PostgresSettingsRepository;
    type Definitions = PostgresReportRepository;
    type Runs = PostgresRunRepository;
    type Outputs = SealedOutputs;
    type Accounts = PlatformAccounts;
    type Journal = Journaling;
    type Holders = PermissionHolders;
    type Audiences = ReaderAudiences;
    type Feeds = SourceFeeds;
    type Grants = PostgresGrantRepository;
    type Team = BellTeam;
    type Trail = PostgresAuditReader;
    type Governance = PostgresGovernanceRepository;
    type Viewers = ReaderViewers;
    type Anomalies = PostgresAnomalyRepository;

    fn certifications(&self) -> &Self::Certifications {
        &self.certifications
    }

    fn settings(&self) -> &Self::Settings {
        &self.settings
    }

    fn definitions(&self) -> &Self::Definitions {
        &self.reports
    }

    fn runs(&self) -> &Self::Runs {
        &self.runs
    }

    fn outputs(&self) -> &Self::Outputs {
        &self.outputs
    }

    fn accounts(&self) -> &Self::Accounts {
        &self.accounts
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn holders(&self) -> &Self::Holders {
        &self.holders
    }

    fn audiences(&self) -> &Self::Audiences {
        &self.audiences
    }

    fn feeds(&self) -> &Self::Feeds {
        &self.feeds
    }

    fn grants(&self) -> &Self::Grants {
        &self.grants
    }

    fn team(&self) -> &Self::Team {
        &self.team
    }

    fn trail(&self) -> &Self::Trail {
        &self.trail
    }

    fn governance(&self) -> &Self::Governance {
        &self.governance
    }

    fn viewers(&self) -> &Self::Viewers {
        &self.viewers
    }

    fn anomalies(&self) -> &Self::Anomalies {
        &self.anomalies
    }
}

fn failing(fails: bool) -> Wired {
    Wired {
        certifications: PostgresCertificationRepository,
        settings: PostgresSettingsRepository,
        reports: PostgresReportRepository,
        runs: PostgresRunRepository,
        outputs: SealedOutputs,
        accounts: PlatformAccounts,
        journal: Journaling {
            fails: AtomicBool::new(fails),
        },
        holders: PermissionHolders,
        audiences: ReaderAudiences,
        feeds: SourceFeeds,
        grants: PostgresGrantRepository,
        team: BellTeam,
        trail: PostgresAuditReader,
        governance: PostgresGovernanceRepository,
        viewers: ReaderViewers,
        anomalies: PostgresAnomalyRepository,
    }
}

const NOW: &str = "2026-12-14T03:00:00Z";

async fn world(app: &Application) {
    app.travel_to(at(NOW));
    let platform = platform();
    let _fake = platform.serve();
    staff(app, &platform).await;
}

type Done<T> = Result<T, AuditRefusal>;

async fn correct(sub: &str, command: Correct) -> Done<Correction> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    in_tenant("maju-jaya", async || {
        govern_audit::correct(&ports(), &tenant, &actor, command).await.unwrap()
    })
    .await
}

async fn retain(sub: &str, category: Category, years: u32) -> Done<u32> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    in_tenant("maju-jaya", async || {
        govern_audit::set_retention(&ports(), &tenant, &actor, SetRetention { category, years })
            .await
            .unwrap()
            .map(|rule| rule.years)
    })
    .await
}

async fn hold(sub: &str, scope: HoldScope, reason: &str) -> Done<Hold> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    let command = PlaceHold {
        scope,
        reason: reason.to_owned(),
    };
    in_tenant("maju-jaya", async || {
        govern_audit::place_hold(&ports(), &tenant, &actor, command)
            .await
            .unwrap()
    })
    .await
}

async fn release(sub: &str, hold_id: u64, reason: &str) -> Done<Hold> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    let command = ReleaseHold {
        hold_id,
        reason: reason.to_owned(),
    };
    in_tenant("maju-jaya", async || {
        govern_audit::release_hold(&ports(), &tenant, &actor, command)
            .await
            .unwrap()
    })
    .await
}

async fn disposable(sub: &str) -> Done<DisposableReport> {
    let (actor, tenant) = (user(sub).await, tenant().await);
    in_tenant("maju-jaya", async || {
        govern_audit::disposable_report(&ports(), &tenant, &actor)
            .await
            .unwrap()
    })
    .await
}

/// What the report counts, as `(month, category, rows)`.
fn counted(report: &DisposableReport) -> Vec<(String, &'static str, u64)> {
    let mut found: Vec<(String, &'static str, u64)> = report
        .months
        .iter()
        .map(|line| (line.month.clone(), line.category.as_str(), line.count))
        .collect();
    found.sort();

    found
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

async fn everything() -> Vec<AuditEvent> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query().order_by(AuditEvent::id.asc()).get().await.unwrap()
    })
    .await
}

fn employee_seven() -> HoldScope {
    HoldScope::Object(Object {
        kind: "employee".to_owned(),
        id: 7,
    })
}

#[laravel::test(app = create)]
async fn correction_adds_a_row_and_never_updates_the_original(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let original = in_tenant("maju-jaya", async || {
        row(
            &maju,
            Some("sub-dewi"),
            "employee.updated",
            Some("employee:7"),
            json!({ "fields": ["full_name"] }),
            Some("c-9"),
            "2026-12-01T03:00:00Z",
        )
        .await
    })
    .await;
    let before = everything().await;
    let sealed = before.iter().find(|entry| entry.id == original).unwrap().clone();

    let written = correct(
        KEEPER,
        Correct {
            audit_event_id: original,
            kind: CorrectionKind::Supersedes,
            reason: "Yang berubah sebenarnya nama panggilan, bukan nama lengkap".to_owned(),
        },
    )
    .await
    .unwrap();

    assert_eq!(
        (written.audit_event_id, written.kind),
        (original, CorrectionKind::Supersedes)
    );
    assert_eq!(written.by_sub, KEEPER);
    // The row is as it was, in every column.
    let after = everything().await;
    let kept = after.iter().find(|entry| entry.id == original).unwrap();
    assert_eq!(kept.action, sealed.action);
    assert_eq!(kept.subject, sealed.subject);
    assert_eq!(kept.actor_sub, sealed.actor_sub);
    assert_eq!(kept.meta.0, sealed.meta.0);
    assert_eq!(kept.created_at, sealed.created_at);
    assert_eq!(kept.correlation_id, sealed.correlation_id);
    assert_eq!(
        (&kept.before_hash, &kept.after_hash),
        (&sealed.before_hash, &sealed.after_hash)
    );
    // One row was added: the note's own entry in the trail, naming the row, and not what the note says.
    assert_eq!(after.len(), before.len() + 1);
    let entry = audited("audit.correction_recorded").await;
    assert_eq!(entry.len(), 1);
    assert_eq!(entry[0].actor_sub.as_deref(), Some(KEEPER));
    assert_eq!(entry[0].subject.as_deref(), Some(&*format!("audit_event:{original}")));
    assert_eq!(
        entry[0].meta.0,
        json!({ "audit_event_id": original, "kind": "supersedes" })
    );
    assert!(!entry[0].meta.0.to_string().contains("nama panggilan"));

    // A second note is another note; the first is not overwritten.
    correct(
        KEEPER,
        Correct {
            audit_event_id: original,
            kind: CorrectionKind::Annotation,
            reason: "Dikonfirmasi oleh HR".to_owned(),
        },
    )
    .await
    .unwrap();
    // The reader shows the notes beside the row, both of them, the oldest first.
    let tenant = tenant().await;
    let reader = user(AUDITOR).await;
    let page = in_tenant("maju-jaya", async || {
        read_trail::search(
            &ports(),
            &tenant,
            &reader,
            TrailFilter {
                action: Some("employee.updated".to_owned()),
                ..TrailFilter::default()
            },
        )
        .await
        .unwrap()
        .unwrap()
    })
    .await;
    assert_eq!(page.entries.len(), 1);
    let notes: Vec<(CorrectionKind, &str)> = page.entries[0]
        .corrections
        .iter()
        .map(|note| (note.kind, note.reason.as_str()))
        .collect();
    assert_eq!(
        notes,
        [
            (
                CorrectionKind::Supersedes,
                "Yang berubah sebenarnya nama panggilan, bukan nama lengkap"
            ),
            (CorrectionKind::Annotation, "Dikonfirmasi oleh HR"),
        ]
    );
    assert_eq!(audited("audit.correction_recorded").await.len(), 2);
}

#[laravel::test(app = create)]
async fn a_correction_needs_a_reason_a_row_of_this_tenant_and_audit_manage(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let sentosa = other_tenant().await;
    let (mine, theirs) = in_tenant("maju-jaya", async || {
        (
            row(
                &maju,
                None,
                "employee.updated",
                Some("employee:7"),
                json!({}),
                None,
                "2026-12-01T03:00:00Z",
            )
            .await,
            row(
                &sentosa,
                None,
                "employee.updated",
                Some("employee:7"),
                json!({}),
                None,
                "2026-12-01T03:00:00Z",
            )
            .await,
        )
    })
    .await;
    let note = |id: u64, reason: &str| Correct {
        audit_event_id: id,
        kind: CorrectionKind::Annotation,
        reason: reason.to_owned(),
    };
    let before = everything().await.len();

    assert_eq!(
        correct(KEEPER, note(mine, "")).await.unwrap_err(),
        AuditRefusal::ReasonRequired
    );
    assert_eq!(
        correct(KEEPER, note(mine, "   \n ")).await.unwrap_err(),
        AuditRefusal::ReasonRequired
    );
    assert_eq!(
        correct(KEEPER, note(mine, &"x".repeat(501))).await.unwrap_err(),
        AuditRefusal::ReasonTooLong
    );
    // Only audit.manage: one who may read the trail, and one who may not, are both refused.
    assert_eq!(
        correct(AUDITOR, note(mine, "ok")).await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    assert_eq!(
        correct(OUTSIDER, note(mine, "ok")).await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    // A row that is not there, and the row of another tenant, are not there.
    assert_eq!(
        correct(KEEPER, note(999_999, "ok")).await.unwrap_err(),
        AuditRefusal::NotFound
    );
    assert_eq!(
        correct(KEEPER, note(theirs, "ok")).await.unwrap_err(),
        AuditRefusal::NotFound
    );

    // Nothing was written by any of them: no note, and no entry for one.
    assert_eq!(everything().await.len(), before);
    let notes = in_tenant("maju-jaya", async || AuditCorrection::query().get().await.unwrap()).await;
    assert!(notes.is_empty());
    // A reason of exactly the longest is taken.
    assert!(correct(KEEPER, note(mine, &"x".repeat(500))).await.is_ok());
}

#[laravel::test(app = create)]
async fn retention_floor_is_five_years(app: Application) {
    world(&app).await;
    assert_eq!(MIN_RETENTION_YEARS, 5);

    for years in [0, 1, 4] {
        assert_eq!(
            retain(KEEPER, Category::Change, years).await.unwrap_err(),
            AuditRefusal::RetentionTooShort,
            "{years}"
        );
    }
    assert_eq!(
        retain(KEEPER, Category::Change, MAX_RETENTION_YEARS + 1)
            .await
            .unwrap_err(),
        AuditRefusal::RetentionTooLong
    );
    // Nothing was kept, and nothing was written about it.
    assert!(audited("audit.retention_set").await.is_empty());
    let rows = in_tenant("maju-jaya", async || AuditRetentionRule::query().get().await.unwrap()).await;
    assert!(rows.is_empty());

    // Five is the least; a rule is changed over the one it had; the same again writes nothing.
    assert_eq!(retain(KEEPER, Category::Change, 5).await.unwrap(), 5);
    assert_eq!(retain(KEEPER, Category::Change, 5).await.unwrap(), 5);
    assert_eq!(retain(KEEPER, Category::Change, 7).await.unwrap(), 7);
    assert_eq!(retain(KEEPER, Category::Security, 10).await.unwrap(), 10);
    let written = audited("audit.retention_set").await;
    assert_eq!(written.len(), 3);
    assert_eq!(
        written[0].meta.0,
        json!({ "category": "change", "years": 5, "previous": null })
    );
    assert_eq!(
        written[1].meta.0,
        json!({ "category": "change", "years": 7, "previous": 5 })
    );
    assert_eq!(
        written[2].meta.0,
        json!({ "category": "security", "years": 10, "previous": null })
    );
    let (actor, tenant) = (user(AUDITOR).await, tenant().await);
    let rules = in_tenant("maju-jaya", async || {
        govern_audit::rules(&ports(), &tenant, &actor).await.unwrap().unwrap()
    })
    .await;
    let kept: Vec<(&str, u32)> = rules.iter().map(|rule| (rule.category.as_str(), rule.years)).collect();
    assert_eq!(kept, [("change", 7), ("security", 10)]);
    assert!(rules.iter().all(|rule| rule.set_by_sub == KEEPER));
    // Only those who keep may set it, and only those who read may read it.
    assert_eq!(
        retain(AUDITOR, Category::Change, 9).await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    let outsider = user(OUTSIDER).await;
    let refused = in_tenant("maju-jaya", async || {
        govern_audit::rules(&ports(), &tenant, &outsider).await.unwrap()
    })
    .await;
    assert_eq!(refused.unwrap_err(), AuditRefusal::NotAllowed);
    // The table itself will not keep less than five either.
    let direct = in_tenant("maju-jaya", async || {
        create!(AuditRetentionRule {
            tenant_id: tenant.id,
            category: "access".to_owned(),
            years: 4,
            set_by_sub: KEEPER.to_owned(),
        })
        .await
    })
    .await;
    assert!(direct.is_err(), "a rule of four years was written");
}

/// Old rows of the tenant, some it keeps for five years and some it keeps for none, and one of
/// another tenant; the day is the 14th of December 2026.
async fn old_rows() {
    let maju = tenant().await;
    let sentosa = other_tenant().await;
    in_tenant("maju-jaya", async || {
        let old = |when: &'static str, by: &'static str, action: &'static str, subject: &'static str| {
            let maju = maju.clone();
            async move { row(&maju, Some(by), action, Some(subject), json!({}), None, when).await }
        };
        old("2015-03-02T03:00:00Z", "sub-dewi", "employee.updated", "employee:7").await;
        old("2015-03-20T03:00:00Z", "sub-dewi", "employee.updated", "employee:8").await;
        // Another kind, for which there is no rule at all.
        old("2015-04-02T03:00:00Z", "sub-dewi", "employee.exported", "employees").await;
        old("2016-01-10T03:00:00Z", "sub-eko", "leave.approved", "leave_request:1").await;
        // An action nobody classified is of no kind, so of no rule.
        old("2015-03-05T03:00:00Z", "sub-dewi", "nowhere.exploded", "employee:7").await;
        // Five years before now is the 14th of December 2021 at three: an hour older is past it.
        old("2021-12-14T02:00:00Z", "sub-dewi", "employee.created", "employee:9").await;
        old("2021-12-14T04:00:00Z", "sub-dewi", "employee.created", "employee:10").await;
        old("2026-06-01T03:00:00Z", "sub-dewi", "employee.updated", "employee:7").await;
        row(
            &sentosa,
            Some("sub-dewi"),
            "employee.updated",
            Some("employee:7"),
            json!({}),
            None,
            "2015-03-02T03:00:00Z",
        )
        .await;
    })
    .await;
}

#[laravel::test(app = create)]
async fn legal_hold_removes_rows_from_the_disposable_report(app: Application) {
    world(&app).await;
    old_rows().await;

    // No rule, nothing is past its time.
    let none = disposable(AUDITOR).await.unwrap();
    assert_eq!((none.total, none.months.len(), none.rules.len()), (0, 0, 0));

    retain(KEEPER, Category::Change, 5).await.unwrap();
    retain(KEEPER, Category::Decision, 5).await.unwrap();
    let report = disposable(AUDITOR).await.unwrap();
    assert_eq!(
        counted(&report),
        [
            ("2015-03".to_owned(), "change", 2),
            ("2016-01".to_owned(), "decision", 1),
            ("2021-12".to_owned(), "change", 1),
        ]
    );
    assert_eq!(report.total, 4);
    assert_eq!(report.as_of, at(NOW));
    assert_eq!(report.rules.len(), 2);

    // A hold on an object keeps its rows, and only its rows.
    let on_object = hold(KEEPER, employee_seven(), "Sengketa perburuhan").await.unwrap();
    let report = disposable(AUDITOR).await.unwrap();
    assert_eq!(
        counted(&report),
        [
            ("2015-03".to_owned(), "change", 1),
            ("2016-01".to_owned(), "decision", 1),
            ("2021-12".to_owned(), "change", 1),
        ]
    );
    assert_eq!(report.total, 3);

    // A hold on a person keeps what they did.
    let on_actor = hold(KEEPER, HoldScope::Actor("sub-eko".to_owned()), "Penyelidikan internal")
        .await
        .unwrap();
    assert_eq!(disposable(AUDITOR).await.unwrap().total, 2);

    // A hold on a period keeps what was written in it, both ends included.
    let on_period = hold(
        KEEPER,
        HoldScope::Period {
            from: at("2021-12-14T02:00:00Z"),
            until: at("2021-12-14T02:00:00Z"),
        },
        "Audit eksternal",
    )
    .await
    .unwrap();
    let report = disposable(AUDITOR).await.unwrap();
    assert_eq!(counted(&report), [("2015-03".to_owned(), "change", 1)]);

    // Released, a hold keeps nothing: the rows are counted again.
    release(KEEPER, on_object.id, "Sengketa selesai").await.unwrap();
    assert_eq!(disposable(AUDITOR).await.unwrap().total, 2);
    release(KEEPER, on_actor.id, "Selesai").await.unwrap();
    release(KEEPER, on_period.id, "Selesai").await.unwrap();
    assert_eq!(disposable(AUDITOR).await.unwrap().total, 4);

    // Nothing was removed by any of it, and the other tenant's old row was never counted.
    let total = everything().await.len();
    assert!(total >= 9);
    let other = in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::tenant_id.eq(other_tenant().await.id))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await;
    assert_eq!(other, 1);
    // Whoever may only keep, and whoever may not read, is not shown the report.
    assert_eq!(disposable(OUTSIDER).await.unwrap_err(), AuditRefusal::NotAllowed);
}

#[laravel::test(app = create)]
async fn a_hold_is_made_of_a_reason_and_a_scope_that_says_what_it_keeps(app: Application) {
    world(&app).await;

    assert_eq!(
        hold(KEEPER, employee_seven(), "").await.unwrap_err(),
        AuditRefusal::ReasonRequired
    );
    assert_eq!(
        hold(KEEPER, employee_seven(), &"x".repeat(501)).await.unwrap_err(),
        AuditRefusal::ReasonTooLong
    );
    for scope in [
        HoldScope::Object(Object {
            kind: "employee".to_owned(),
            id: 0,
        }),
        HoldScope::Object(Object {
            kind: String::new(),
            id: 7,
        }),
        HoldScope::Actor("  ".to_owned()),
        HoldScope::Period {
            from: at("2021-12-15T00:00:00Z"),
            until: at("2021-12-14T00:00:00Z"),
        },
    ] {
        assert_eq!(
            hold(KEEPER, scope.clone(), "Alasan").await.unwrap_err(),
            AuditRefusal::BadScope,
            "{scope:?}"
        );
    }
    assert_eq!(
        hold(AUDITOR, employee_seven(), "Alasan").await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    assert!(audited("audit.legal_hold_placed").await.is_empty());

    let placed = hold(KEEPER, employee_seven(), "  Sengketa perburuhan  ").await.unwrap();
    assert_eq!(placed.reason, "Sengketa perburuhan");
    assert_eq!(placed.placed_by_sub, KEEPER);
    assert_eq!(placed.released, None);
    let written = audited("audit.legal_hold_placed").await;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].meta.0, json!({ "hold_id": placed.id, "scope": "object" }));
    assert!(!written[0].meta.0.to_string().contains("Sengketa"));
    // Holds may overlap.
    hold(KEEPER, employee_seven(), "Sengketa lain").await.unwrap();
    let (actor, tenant) = (user(AUDITOR).await, tenant().await);
    let held = in_tenant("maju-jaya", async || {
        govern_audit::holds(&ports(), &tenant, &actor, false)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(held.len(), 2);
    assert!(held[0].id > held[1].id, "the newest first");
}

#[laravel::test(app = create)]
async fn release_hold_requires_reason_and_is_audited(app: Application) {
    world(&app).await;
    let placed = hold(KEEPER, HoldScope::Actor("sub-dewi".to_owned()), "Penyelidikan")
        .await
        .unwrap();

    assert_eq!(
        release(KEEPER, placed.id, "").await.unwrap_err(),
        AuditRefusal::ReasonRequired
    );
    assert_eq!(
        release(KEEPER, placed.id, "  ").await.unwrap_err(),
        AuditRefusal::ReasonRequired
    );
    assert_eq!(
        release(KEEPER, placed.id, &"x".repeat(501)).await.unwrap_err(),
        AuditRefusal::ReasonTooLong
    );
    assert_eq!(
        release(AUDITOR, placed.id, "Selesai").await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    assert_eq!(
        release(KEEPER, 999_999, "Selesai").await.unwrap_err(),
        AuditRefusal::NotFound
    );
    // Every refusal left the hold in force and the trail without a release.
    assert!(audited("audit.legal_hold_released").await.is_empty());
    let still = in_tenant("maju-jaya", async || AuditLegalHold::query().get().await.unwrap()).await;
    assert!(still[0].released_at.is_none());

    let released = release(KEEPER, placed.id, "Penyelidikan selesai tanpa temuan")
        .await
        .unwrap();
    let by = released.released.expect("it is released");
    assert_eq!(
        (by.by_sub.as_str(), by.reason.as_str()),
        (KEEPER, "Penyelidikan selesai tanpa temuan")
    );
    assert_eq!(by.at, at(NOW));
    let written = audited("audit.legal_hold_released").await;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].actor_sub.as_deref(), Some(KEEPER));
    assert_eq!(written[0].meta.0, json!({ "hold_id": placed.id, "scope": "actor" }));
    assert!(!written[0].meta.0.to_string().contains("tanpa temuan"));
    // A hold is released once; and it is kept, with what was said.
    assert_eq!(
        release(KEEPER, placed.id, "Lagi").await.unwrap_err(),
        AuditRefusal::AlreadyReleased
    );
    assert_eq!(audited("audit.legal_hold_released").await.len(), 1);
    let (actor, tenant) = (user(AUDITOR).await, tenant().await);
    let (in_force, all) = in_tenant("maju-jaya", async || {
        (
            govern_audit::holds(&ports(), &tenant, &actor, false)
                .await
                .unwrap()
                .unwrap(),
            govern_audit::holds(&ports(), &tenant, &actor, true)
                .await
                .unwrap()
                .unwrap(),
        )
    })
    .await;
    assert!(in_force.is_empty());
    assert_eq!(all.len(), 1);
    assert_eq!(
        all[0].released.as_ref().unwrap().reason,
        "Penyelidikan selesai tanpa temuan"
    );
}

/// Whether the database refuses the statement. Only the statements named here are run.
async fn fails(what: &str) -> bool {
    in_tenant("maju-jaya", async || match what {
        "truncate corrections" => laravel::db::query!("TRUNCATE audit_corrections")
            .statement()
            .await
            .is_err(),
        "truncate holds" => laravel::db::query!("TRUNCATE audit_legal_holds")
            .statement()
            .await
            .is_err(),
        "truncate audit" => laravel::db::query!("TRUNCATE audit_events").statement().await.is_err(),
        "delete audit" => laravel::db::query!("DELETE FROM audit_events")
            .statement()
            .await
            .is_err(),
        "update audit" => laravel::db::query!("UPDATE audit_events SET action = 'x'")
            .statement()
            .await
            .is_err(),
        other => panic!("no statement is named {other}"),
    })
    .await
}

async fn triggers(table: &str) -> Vec<String> {
    let table = table.to_owned();
    in_tenant("maju-jaya", async || {
        laravel::db::query!(
            "SELECT tgname::text AS value FROM pg_trigger WHERE tgrelid = ('hrms.' || {table})::regclass AND NOT tgisinternal ORDER BY 1"
        )
        .select()
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<String>("value").unwrap())
        .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn the_tables_that_are_evidence_refuse_to_be_changed_or_emptied(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let original = in_tenant("maju-jaya", async || {
        row(
            &maju,
            None,
            "employee.updated",
            Some("employee:7"),
            json!({}),
            None,
            "2026-12-01T03:00:00Z",
        )
        .await
    })
    .await;
    correct(
        KEEPER,
        Correct {
            audit_event_id: original,
            kind: CorrectionKind::Annotation,
            reason: "Catatan".to_owned(),
        },
    )
    .await
    .unwrap();
    let active = hold(KEEPER, employee_seven(), "Sengketa").await.unwrap();
    let spent = hold(KEEPER, HoldScope::Actor("sub-eko".to_owned()), "Penyelidikan")
        .await
        .unwrap();
    release(KEEPER, spent.id, "Selesai").await.unwrap();

    // A note beside a row: neither changed nor removed nor emptied.
    let note = in_tenant("maju-jaya", async || {
        let changed = update!(AuditCorrection::query() { reason: "Diubah".to_owned() }).await;
        let removed = AuditCorrection::query().delete().await;
        (changed.is_err(), removed.is_err())
    })
    .await;
    assert_eq!(note, (true, true), "a note was changed or removed");
    assert!(fails("truncate corrections").await, "the notes were emptied");

    // A hold: never removed, never emptied, and what it holds and why is never changed.
    let hold_row = in_tenant("maju-jaya", async || {
        let removed = AuditLegalHold::query().delete().await;
        let reworded = update!(AuditLegalHold::query().filter(AuditLegalHold::id.eq(active.id)) {
            reason: "Alasan lain".to_owned(),
        })
        .await;
        let moved = update!(AuditLegalHold::query().filter(AuditLegalHold::id.eq(active.id)) {
            actor_sub: Some("sub-lain".to_owned()),
        })
        .await;
        // Once released, nothing about it changes: not even what was said on releasing.
        let revised = update!(AuditLegalHold::query().filter(AuditLegalHold::id.eq(spent.id)) {
            release_reason: Some("Lain".to_owned()),
        })
        .await;
        let reopened = update!(AuditLegalHold::query().filter(AuditLegalHold::id.eq(spent.id)) {
            released_at: None::<laravel::time::Timestamp>,
        })
        .await;
        (
            removed.is_err(),
            reworded.is_err(),
            moved.is_err(),
            revised.is_err(),
            reopened.is_err(),
        )
    })
    .await;
    assert_eq!(
        hold_row,
        (true, true, true, true, true),
        "a hold was removed or changed"
    );
    assert!(fails("truncate holds").await, "the holds were emptied");
    let kept = in_tenant("maju-jaya", async || AuditLegalHold::query().get().await.unwrap()).await;
    assert_eq!(kept.len(), 2);
    assert_eq!(kept.iter().find(|row| row.id == active.id).unwrap().reason, "Sengketa");

    // The triggers are the tables' own.
    assert_eq!(
        triggers("audit_corrections").await,
        ["audit_corrections_append_only", "audit_corrections_no_truncate"]
    );
    assert_eq!(
        triggers("audit_legal_holds").await,
        [
            "audit_legal_holds_no_delete",
            "audit_legal_holds_no_truncate",
            "audit_legal_holds_release_only"
        ]
    );
}

#[laravel::test(app = create)]
async fn audit_stays_append_only_after_the_governance_migration(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let original = in_tenant("maju-jaya", async || {
        row(
            &maju,
            None,
            "employee.updated",
            Some("employee:7"),
            json!({ "n": 1 }),
            None,
            "2026-12-01T03:00:00Z",
        )
        .await
    })
    .await;
    // Everything the keepers can do, done.
    correct(
        KEEPER,
        Correct {
            audit_event_id: original,
            kind: CorrectionKind::Supersedes,
            reason: "Koreksi".to_owned(),
        },
    )
    .await
    .unwrap();
    retain(KEEPER, Category::Change, 5).await.unwrap();
    let placed = hold(KEEPER, employee_seven(), "Sengketa").await.unwrap();
    release(KEEPER, placed.id, "Selesai").await.unwrap();
    let before = everything().await.len();

    // The row, and any other, can neither be changed nor removed, nor the trail emptied.
    let outcome = in_tenant("maju-jaya", async || {
        let changed = update!(AuditEvent::query().filter(AuditEvent::id.eq(original)) {
            meta: Json(json!({ "n": 2 })),
        })
        .await;
        let removed = AuditEvent::query().filter(AuditEvent::id.eq(original)).delete().await;
        let all_removed = AuditEvent::query().delete().await;
        (changed.is_err(), removed.is_err(), all_removed.is_err())
    })
    .await;
    assert_eq!(outcome, (true, true, true), "the trail was changed");
    assert!(fails("truncate audit").await, "the trail was emptied");
    assert!(fails("delete audit").await);
    assert!(fails("update audit").await);
    // Both triggers are still on it, and still the only ones.
    assert_eq!(
        triggers("audit_events").await,
        ["audit_events_append_only", "audit_events_no_truncate"]
    );
    let after = everything().await;
    assert_eq!(after.len(), before);
    assert_eq!(
        after.iter().find(|entry| entry.id == original).unwrap().meta.0,
        json!({ "n": 1 })
    );
}

fn sources(under: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(under).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "tests") {
                continue;
            }
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// The code of a file, without the lines that only say something.
fn code_of(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn application_never_deletes_audit_rows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root.join("domains/analytics"), &mut files);
    sources(&root.join("shared/audit"), &mut files);
    // A scan that reads almost nothing is a broken scan, not a clean one.
    assert!(files.len() >= 40, "the scan read only {} files", files.len());
    let writes_the_trail = files.iter().filter(|path| code_of(path).contains("AuditEvent")).count();
    assert!(
        writes_the_trail >= 3,
        "the scan did not find where the trail is read and written"
    );

    let mut found = Vec::new();
    for path in &files {
        let code = code_of(path);
        let lowered = code.to_lowercase();
        for forbidden in [
            "delete from audit_events",
            "truncate audit_events",
            "truncate table audit_events",
            "update audit_events",
            "drop table audit_events",
            "drop trigger",
            "disable trigger",
            "refuse_audit_change",
        ] {
            if lowered.contains(forbidden) {
                found.push(format!("{}: {forbidden}", path.display()));
            }
        }
        // Wherever the trail's model is used, it is not deleted from and not updated.
        if code.contains("AuditEvent") {
            for forbidden in [".delete(", "delete!(", "update!(AuditEvent", "AuditEvent::delete"] {
                if code.contains(forbidden) {
                    found.push(format!("{}: {forbidden}", path.display()));
                }
            }
        }
    }

    assert!(
        found.is_empty(),
        "the application removes or changes audit rows:\n{}",
        found.join("\n")
    );
}

#[laravel::test(app = create)]
async fn viewer_without_audit_manage_or_view_gets_403_from_the_keeping_too(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let id = in_tenant("maju-jaya", async || {
        row(
            &maju,
            None,
            "employee.updated",
            Some("employee:7"),
            json!({}),
            None,
            "2026-12-01T03:00:00Z",
        )
        .await
    })
    .await;
    let placed = hold(KEEPER, employee_seven(), "Sengketa").await.unwrap();
    let before = everything().await.len();

    // One who only reads may not keep.
    let note = Correct {
        audit_event_id: id,
        kind: CorrectionKind::Annotation,
        reason: "Catatan".to_owned(),
    };
    assert_eq!(
        correct(AUDITOR, note.clone()).await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    assert_eq!(
        retain(AUDITOR, Category::Change, 9).await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    assert_eq!(
        hold(AUDITOR, employee_seven(), "x").await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    assert_eq!(
        release(AUDITOR, placed.id, "x").await.unwrap_err(),
        AuditRefusal::NotAllowed
    );
    // One who holds neither may not even read what is kept.
    assert_eq!(correct(OUTSIDER, note).await.unwrap_err(), AuditRefusal::NotAllowed);
    assert_eq!(disposable(OUTSIDER).await.unwrap_err(), AuditRefusal::NotAllowed);
    let (actor, tenant) = (user(OUTSIDER).await, tenant().await);
    let held = in_tenant("maju-jaya", async || {
        govern_audit::holds(&ports(), &tenant, &actor, true).await.unwrap()
    })
    .await;
    assert_eq!(held.unwrap_err(), AuditRefusal::NotAllowed);
    let kept = in_tenant("maju-jaya", async || {
        govern_audit::rules(&ports(), &tenant, &actor).await.unwrap()
    })
    .await;
    assert_eq!(kept.unwrap_err(), AuditRefusal::NotAllowed);
    assert_eq!(everything().await.len(), before);

    // How each refusal reaches a client.
    assert_eq!(audit_status(AuditRefusal::NotAllowed), (403, "forbidden"));
    assert_eq!(audit_status(AuditRefusal::NotFound), (404, "not_found"));
    assert_eq!(audit_status(AuditRefusal::AlreadyReleased), (409, "already_released"));
    for refusal in [
        AuditRefusal::ReasonRequired,
        AuditRefusal::ReasonTooLong,
        AuditRefusal::RetentionTooShort,
        AuditRefusal::RetentionTooLong,
        AuditRefusal::BadScope,
    ] {
        assert_eq!(audit_status(refusal), (422, "validation_failed"), "{refusal:?}");
    }
}

/// The use case already refuses a floor under five years; the table refuses it too, for whoever
/// writes to it without the use case.
#[laravel::test(app = create)]
async fn the_floor_of_five_years_is_the_tables_own(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let rule = |years: i32| {
        let maju = maju.clone();
        async move {
            in_tenant("maju-jaya", async || {
                create!(AuditRetentionRule {
                    tenant_id: maju.id,
                    category: format!("change-{years}"),
                    years: years,
                    set_by_sub: "sub-penjaga".to_owned(),
                })
                .await
            })
            .await
        }
    };

    assert!(rule(4).await.is_err(), "four years is not kept");
    assert!(rule(5).await.is_ok(), "five years is");
}

#[laravel::test(app = create)]
async fn another_tenants_rules_holds_notes_and_rows_are_neither_seen_nor_touched(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let sentosa = other_tenant().await;
    let (theirs, their_hold) = in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&sentosa);
        // Theirs is by someone else, and their hold is on the person whose rows are ours: a reading
        // that took the other tenant's rows would count theirs, and one that took its hold would lose ours.
        let id = row(
            &sentosa,
            Some("sub-lain"),
            "employee.updated",
            Some("employee:7"),
            json!({}),
            None,
            "2015-03-02T03:00:00Z",
        )
        .await;
        PostgresGovernanceRepository
            .add_correction(
                scope,
                crate::domains::analytics::domain::governance::NewCorrection {
                    audit_event_id: id,
                    kind: CorrectionKind::Annotation,
                    reason: "RAHASIA-SENTOSA".to_owned(),
                    by_sub: "sub-lain".to_owned(),
                },
            )
            .await
            .unwrap();
        let held = PostgresGovernanceRepository
            .add_hold(
                scope,
                NewHold {
                    scope: HoldScope::Actor("sub-dewi".to_owned()),
                    reason: "RAHASIA-SENTOSA".to_owned(),
                    placed_by_sub: "sub-lain".to_owned(),
                },
            )
            .await
            .unwrap();
        PostgresGovernanceRepository
            .save_rule(scope, Category::Change, 20, "sub-lain")
            .await
            .unwrap();

        (id, held.id)
    })
    .await;

    // None of it is seen from here.
    let (actor, tenant) = (user(KEEPER).await, tenant().await);
    let (rules, holds, report, page) = in_tenant("maju-jaya", async || {
        (
            govern_audit::rules(&ports(), &tenant, &actor).await.unwrap().unwrap(),
            govern_audit::holds(&ports(), &tenant, &actor, true)
                .await
                .unwrap()
                .unwrap(),
            govern_audit::disposable_report(&ports(), &tenant, &actor)
                .await
                .unwrap()
                .unwrap(),
            read_trail::search(&ports(), &tenant, &actor, TrailFilter::default())
                .await
                .unwrap()
                .unwrap(),
        )
    })
    .await;
    assert!(rules.is_empty() && holds.is_empty());
    assert_eq!((report.total, report.rules.len()), (0, 0));
    assert!(
        page.entries.iter().all(|entry| entry.id != theirs),
        "another tenant's row was read"
    );

    // A rule here changes no rule there, and a hold there holds nothing here.
    retain(KEEPER, Category::Change, 5).await.unwrap();
    let mine = in_tenant("maju-jaya", async || {
        row(
            &maju,
            Some("sub-dewi"),
            "employee.updated",
            Some("employee:7"),
            json!({}),
            None,
            "2015-03-02T03:00:00Z",
        )
        .await
    })
    .await;
    assert_eq!(disposable(KEEPER).await.unwrap().total, 1);
    let theirs_rule = in_tenant("maju-jaya", async || {
        AuditRetentionRule::query()
            .filter(AuditRetentionRule::tenant_id.eq(other_tenant().await.id))
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(theirs_rule.len(), 1);
    assert_eq!(theirs_rule[0].years, 20);

    // Their row and their hold are not there to correct or to release.
    let note = |id| Correct {
        audit_event_id: id,
        kind: CorrectionKind::Annotation,
        reason: "ok".to_owned(),
    };
    assert_eq!(correct(KEEPER, note(theirs)).await.unwrap_err(), AuditRefusal::NotFound);
    assert_eq!(
        release(KEEPER, their_hold, "ok").await.unwrap_err(),
        AuditRefusal::NotFound
    );
    assert!(correct(KEEPER, note(mine)).await.is_ok());
    let theirs_hold = in_tenant("maju-jaya", async || {
        PostgresGovernanceRepository
            .find_hold(TenantScope::of(&other_tenant().await), their_hold)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert!(theirs_hold.released.is_none(), "another tenant's hold was released");
    // What the repositories give is cut by the tenant, not by the id: the same id read as this tenant.
    let as_mine = in_tenant("maju-jaya", async || {
        (
            PostgresGovernanceRepository
                .find_hold(TenantScope::of(&maju), their_hold)
                .await
                .unwrap(),
            PostgresAuditReader.find(TenantScope::of(&maju), theirs).await.unwrap(),
        )
    })
    .await;
    assert_eq!(as_mine, (None, None));
}

#[laravel::test(app = create)]
async fn a_failed_audit_leaves_no_note_hold_release_or_rule_behind(app: Application) {
    world(&app).await;
    let maju = tenant().await;
    let id = in_tenant("maju-jaya", async || {
        row(
            &maju,
            None,
            "employee.updated",
            Some("employee:7"),
            json!({}),
            None,
            "2026-12-01T03:00:00Z",
        )
        .await
    })
    .await;
    let placed = hold(KEEPER, employee_seven(), "Sengketa").await.unwrap();
    let before = everything().await.len();
    let actor = user(KEEPER).await;
    let broken = failing(true);

    let outcome = in_tenant("maju-jaya", async || {
        let tenant = tenant().await;
        let corrected = govern_audit::correct(
            &broken,
            &tenant,
            &actor,
            Correct {
                audit_event_id: id,
                kind: CorrectionKind::Annotation,
                reason: "Catatan".to_owned(),
            },
        )
        .await;
        let retained = govern_audit::set_retention(
            &broken,
            &tenant,
            &actor,
            SetRetention {
                category: Category::Change,
                years: 6,
            },
        )
        .await;
        let held = govern_audit::place_hold(
            &broken,
            &tenant,
            &actor,
            PlaceHold {
                scope: HoldScope::Actor("sub-eko".to_owned()),
                reason: "Alasan".to_owned(),
            },
        )
        .await;
        let released = govern_audit::release_hold(
            &broken,
            &tenant,
            &actor,
            ReleaseHold {
                hold_id: placed.id,
                reason: "Selesai".to_owned(),
            },
        )
        .await;

        (corrected.is_err(), retained.is_err(), held.is_err(), released.is_err())
    })
    .await;
    assert_eq!(
        outcome,
        (true, true, true, true),
        "an act went through without its audit"
    );

    let (notes, rules, holds) = in_tenant("maju-jaya", async || {
        (
            AuditCorrection::query().get().await.unwrap(),
            AuditRetentionRule::query().get().await.unwrap(),
            AuditLegalHold::query().get().await.unwrap(),
        )
    })
    .await;
    assert!(notes.is_empty(), "a note was kept without its audit");
    assert!(rules.is_empty(), "a rule was kept without its audit");
    assert_eq!(holds.len(), 1, "a hold was placed without its audit");
    assert!(holds[0].released_at.is_none(), "a hold was released without its audit");
    assert_eq!(everything().await.len(), before);
}
