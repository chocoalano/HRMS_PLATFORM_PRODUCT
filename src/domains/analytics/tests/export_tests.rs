//! Exporting the file of a run: what each class asks, who may agree, and what a grant gives, once. The
//! file of identity numbers shares the table of requests and is left as it was.

use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::civil::DateTime;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use super::audience_tests::{World, user, world};
use super::run_tests::{bearers_of, december, saved, spec};
use crate::domains::analytics::infrastructure::postgres_grant_repository::PostgresGrantRepository;
use crate::domains::analytics::infrastructure::postgres_run_repository::PostgresRunRepository;
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::infrastructure::records::AnalyticsExportRequest;
use crate::domains::analytics::infrastructure::run_files::SealedOutputs;
use crate::domains::analytics::{
    AccessWatch, Classification, DecideExport, ExportFormat, ExportRefusal, Gate, Grant, GrantRepository as _,
    GrantState, Holds, NewGrant, NewRun, Outcome, Outputs as _, Report, ReportSpec, RequestExport, Ruling, Run,
    RunKind, RunRepository as _, RunStatus, Settings, SettingsRepository as _, TakeExport, Taken, Verdict,
    WorkingHours, export_reports, gate, ports,
};
use crate::domains::employees::records::ExportRequest as IdentityRequestRow;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::files::spreadsheet::{csv_bytes, safe_cell};
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{let_out, suspends, told_to};
use crate::testing::fixtures::{api, break_audit, create, in_tenant, platform, tenant_id};

pub(super) const ASKER: &str = "sub-sari";
pub(super) const APPROVER: &str = "sub-dewi";
pub(super) const EXPORTER: &str = "sub-eko";
pub(super) const TRUSTED: &str = "sub-budi";
pub(super) const KEEPER: &str = "sub-tamu";

const FIVE_PEOPLE: [&str; 2] = ["number", "name"];

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

// The rules that need no database.

#[test]
fn the_gate_of_a_class_is_the_table_of_the_design() {
    let internal = Gate {
        holds: Holds::View,
        needs_purpose: false,
        needs_approval: false,
    };
    assert_eq!(gate(Classification::Internal, false), internal);
    // What the tenant decides about people's rows changes nothing for a count.
    assert_eq!(gate(Classification::Internal, true), internal);

    let own_rows = Gate {
        holds: Holds::Export,
        needs_purpose: true,
        needs_approval: false,
    };
    assert_eq!(gate(Classification::Confidential, false), own_rows);
    assert_eq!(
        gate(Classification::Confidential, true),
        Gate {
            needs_approval: true,
            ..own_rows
        }
    );

    // Money and assessments are agreed to by another, whatever the tenant says.
    let money = Gate {
        holds: Holds::Export,
        needs_purpose: true,
        needs_approval: true,
    };
    assert_eq!(gate(Classification::Sensitive, false), money);
    assert_eq!(gate(Classification::Sensitive, true), money);
}

fn grant(verdict: Verdict, expires: Option<Timestamp>) -> Grant {
    Grant {
        id: 1,
        run_id: 2,
        requested_by_sub: ASKER.to_owned(),
        purpose: "Rapat".to_owned(),
        format: ExportFormat::Csv,
        class: Classification::Sensitive,
        verdict,
        decided_by_sub: Some(APPROVER.to_owned()),
        expires_at: expires,
        watermark: "abc".to_owned(),
        max_downloads: 1,
        download_count: 0,
        revoked_at: None,
        alerted_at: None,
        created_at: at("2026-12-14T03:00:00Z"),
    }
}

#[test]
fn a_grant_stands_where_its_row_says() {
    let now = at("2026-12-14T03:00:00Z");
    let until = Some(now + 24.hours());

    assert_eq!(grant(Verdict::Pending, None).state(now), GrantState::Pending);
    assert_eq!(grant(Verdict::Rejected, None).state(now), GrantState::Rejected);
    assert_eq!(grant(Verdict::Approved, until).state(now), GrantState::Approved);
    // The last moment still counts, the next does not.
    assert_eq!(
        grant(Verdict::Approved, until).state(now + 24.hours()),
        GrantState::Approved
    );
    assert_eq!(
        grant(Verdict::Approved, until).state(now + 24.hours() + 1.seconds()),
        GrantState::Expired
    );
    let used = Grant {
        download_count: 1,
        ..grant(Verdict::Approved, until)
    };
    assert_eq!(used.state(now), GrantState::Spent);
    // Used up and also lapsed: it was used up.
    assert_eq!(used.state(now + 48.hours()), GrantState::Spent);
    let taken_back = Grant {
        revoked_at: Some(now),
        ..grant(Verdict::Approved, until)
    };
    assert_eq!(taken_back.state(now), GrantState::Revoked);
    // A grant taken back and then used up cannot happen; one taken back after it lapsed was taken back.
    assert_eq!(taken_back.state(now + 48.hours()), GrantState::Revoked);
    // Nothing is approved without a time to end it.
    assert_eq!(grant(Verdict::Approved, None).state(now), GrantState::Expired);
    // Two downloads where two are allowed.
    let two = Grant {
        max_downloads: 2,
        download_count: 1,
        ..grant(Verdict::Approved, until)
    };
    assert_eq!(two.state(now), GrantState::Approved);
}

fn local(text: &str) -> DateTime {
    text.parse().unwrap()
}

#[test]
fn the_working_day_is_seven_to_seven_on_weekdays() {
    // 2026-12-14 is a Monday.
    assert!(!WorkingHours::default().is_after(local("2026-12-14T07:00:00")));
    assert!(!WorkingHours::default().is_after(local("2026-12-14T12:30:00")));
    assert!(!WorkingHours::default().is_after(local("2026-12-14T18:59:59")));
    assert!(WorkingHours::default().is_after(local("2026-12-14T19:00:00")));
    assert!(WorkingHours::default().is_after(local("2026-12-14T23:30:00")));
    assert!(WorkingHours::default().is_after(local("2026-12-14T06:59:59")));
    assert!(WorkingHours::default().is_after(local("2026-12-14T00:00:00")));
    // A Saturday and a Sunday are not a working day, whatever the hour.
    assert!(WorkingHours::default().is_after(local("2026-12-19T10:00:00")));
    assert!(WorkingHours::default().is_after(local("2026-12-20T10:00:00")));
}

#[test]
fn a_refusal_has_its_own_word_for_the_trail_and_a_sentence_for_the_person() {
    use ExportRefusal::*;
    let all = [
        NotFound,
        NotAllowed,
        NotReady,
        PurposeRequired,
        PurposeTooLong,
        OwnRequest,
        NotApprover,
        AlreadyDecided,
        NotRevocable,
        NotApproved,
        Rejected,
        Revoked,
        Expired,
        Spent,
        AccountVoid,
        PermissionLost,
        FileGone,
        TooManyRows,
    ];
    let mut codes: Vec<&str> = all.iter().map(|refusal| refusal.code()).collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), all.len());
    for refusal in all {
        assert!(!refusal.message().is_empty());
        // A sentence tells no one's name, and no number.
        assert!(
            !refusal
                .message()
                .chars()
                .any(|character| character.is_ascii_digit() && refusal != PurposeTooLong && refusal != TooManyRows)
        );
    }
}

// What the database needs.

async fn tenant_row() -> Tenant {
    crate::testing::fixtures::workforce::tenant().await
}

pub(super) async fn hold(sub: &str, permissions: &[&str]) {
    let tenant = tenant_row().await;
    in_tenant("maju-jaya", async || {
        let person = User::first_where(User::sub.eq(sub)).await.unwrap().unwrap();
        let permissions: Vec<String> = permissions.iter().map(|name| (*name).to_owned()).collect();
        access::sync_access(&person, &tenant, &[], &permissions).await.unwrap();
    })
    .await;
}

/// Sari asks; Dewi may agree; Eko may export but is not trusted with the numbers; Budi is trusted and may
/// not export, and reads the trail; Tamu manages the trail and nothing else.
pub(super) async fn staff() {
    hold(
        ASKER,
        &[
            permission::ANALYTICS_VIEW,
            permission::ANALYTICS_EXPORT,
            permission::EMPLOYEES_VIEW,
        ],
    )
    .await;
    hold(
        APPROVER,
        &[
            permission::ANALYTICS_VIEW,
            permission::ANALYTICS_EXPORT,
            permission::EMPLOYEES_SENSITIVE,
        ],
    )
    .await;
    hold(EXPORTER, &[permission::ANALYTICS_VIEW, permission::ANALYTICS_EXPORT]).await;
    hold(
        TRUSTED,
        &[
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_SENSITIVE,
            permission::AUDIT_VIEW,
        ],
    )
    .await;
    hold(KEEPER, &[permission::ANALYTICS_VIEW, permission::AUDIT_MANAGE]).await;
}

/// A report of the given shape, and a run of it that is over, whose file is in the vault.
pub(super) async fn ready(world: &World, sub: &str, spec: ReportSpec) -> (Report, Run) {
    let report = saved(world, sub, spec).await;
    let tenant = tenant_row().await;
    let run = in_tenant("maju-jaya", async || {
        let rows = vec![
            vec!["number".to_owned(), "name".to_owned()],
            vec!["E-1".to_owned(), safe_cell("Dewi Lestari")],
            vec!["E-2".to_owned(), safe_cell("=HYPERLINK(\"x\")")],
        ];
        let file = SealedOutputs.keep(&tenant, &csv_bytes(&rows).unwrap()).await.unwrap();

        PostgresRunRepository
            .create(
                TenantScope::of(&tenant),
                NewRun {
                    definition_id: report.definition.id,
                    report_version: 1,
                    dataset: report.version.spec.dataset.clone(),
                    kind: RunKind::Run,
                    requested_by_sub: sub.to_owned(),
                    params: december(),
                    purpose: None,
                    correlation_id: "k7".to_owned(),
                    outcome: Some(Outcome {
                        status: RunStatus::Succeeded,
                        effective_scope: Some(json!({ "audience": "company", "people": null, "branches": [] })),
                        row_count: Some(2),
                        as_of: Some(laravel::now().timestamp()),
                        lineage: None,
                        certification: Some("uncertified".to_owned()),
                        output_file: Some(file),
                        output_expires_at: Some(laravel::now().timestamp() + (7 * 24).hours()),
                        error: None,
                    }),
                },
            )
            .await
            .unwrap()
    })
    .await;

    (report, run)
}

pub(super) fn internal() -> ReportSpec {
    spec("employees.roster", &["department"])
}

pub(super) fn confidential() -> ReportSpec {
    roster_of(&FIVE_PEOPLE)
}

fn roster_of(fields: &[&str]) -> ReportSpec {
    spec("employees.roster", fields)
}

pub(super) fn sensitive() -> ReportSpec {
    spec("payroll.person_figures", &["number", "gross"])
}

async fn ask(
    world: &World,
    sub: &str,
    ready: &(Report, Run),
    purpose: Option<&str>,
    format: ExportFormat,
) -> Result<Grant, ExportRefusal> {
    let actor = user(sub).await;
    in_tenant("maju-jaya", async || {
        let command = RequestExport {
            report_id: ready.0.definition.public_id.clone(),
            run_id: ready.1.public_id.clone(),
            purpose: purpose.map(str::to_owned),
            format,
        };

        export_reports::request(&ports(), &world.tenant, &actor, command)
            .await
            .unwrap()
    })
    .await
}

async fn rule(
    world: &World,
    sub: &str,
    ready: &(Report, Run),
    id: u64,
    ruling: Ruling,
) -> Result<Grant, ExportRefusal> {
    let actor = user(sub).await;
    in_tenant("maju-jaya", async || {
        let command = DecideExport {
            report_id: ready.0.definition.public_id.clone(),
            run_id: ready.1.public_id.clone(),
            export_id: id,
            ruling,
        };

        export_reports::decide(&ports(), &world.tenant, &actor, command)
            .await
            .unwrap()
    })
    .await
}

async fn take(world: &World, sub: &str, ready: &(Report, Run), id: u64) -> Result<Taken, ExportRefusal> {
    let actor = user(sub).await;
    in_tenant("maju-jaya", async || {
        let command = TakeExport {
            report_id: ready.0.definition.public_id.clone(),
            run_id: ready.1.public_id.clone(),
            export_id: id,
        };

        export_reports::take(&ports(), &world.tenant, &actor, command)
            .await
            .unwrap()
    })
    .await
}

pub(super) async fn rows() -> Vec<AnalyticsExportRequest> {
    in_tenant("maju-jaya", async || {
        AnalyticsExportRequest::query()
            .filter(AnalyticsExportRequest::kind.eq("report"))
            .order_by(AnalyticsExportRequest::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

/// The trail of the exports, the oldest first, as (action, meta).
pub(super) async fn trail() -> Vec<(String, serde_json::Value)> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.starts_with("analytics.report_export_"))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| (event.action, event.meta.0))
            .collect()
    })
    .await
}

fn actions(trail: &[(String, serde_json::Value)]) -> Vec<&str> {
    trail.iter().map(|(action, _)| action.as_str()).collect()
}

fn text(taken: &Taken) -> String {
    String::from_utf8_lossy(&taken.bytes)
        .trim_start_matches('\u{FEFF}')
        .to_owned()
}

/// Sari's sensitive report, agreed to by Dewi, ready to be taken.
async fn approved(world: &World) -> ((Report, Run), Grant) {
    let made = ready(world, ASKER, sensitive()).await;
    let asked = ask(world, ASKER, &made, Some("Rapat direksi"), ExportFormat::Csv)
        .await
        .unwrap();
    let granted = rule(world, APPROVER, &made, asked.id, Ruling::Approve).await.unwrap();

    (made, granted)
}

// The classes.

#[laravel::test(app = create)]
async fn internal_class_needs_no_purpose_or_approval_but_is_logged(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    // Someone who may only look: a count is not about anyone.
    hold(ASKER, &[permission::ANALYTICS_VIEW, permission::EMPLOYEES_VIEW]).await;
    let made = ready(&world, ASKER, internal()).await;

    let granted = ask(&world, ASKER, &made, None, ExportFormat::Csv).await.unwrap();

    assert_eq!(granted.class, Classification::Internal);
    assert_eq!(granted.state(laravel::now().timestamp()), GrantState::Approved);
    assert_eq!(granted.decided_by_sub, None);
    assert_eq!(granted.purpose, "");
    assert_eq!(granted.expires_at, Some(laravel::now().timestamp() + 24.hours()));
    let kept = rows().await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].kind, "report");
    assert_eq!(kept[0].classification.as_deref(), Some("internal"));
    assert_eq!(kept[0].report_run_id, Some(made.1.id));
    assert_eq!(kept[0].max_downloads, 1);
    assert_eq!(kept[0].download_count, 0);

    let taken = take(&world, ASKER, &made, granted.id).await.unwrap();
    assert!(text(&taken).contains("number,name") || text(&taken).contains("department") || !taken.bytes.is_empty());
    let logged = trail().await;
    assert_eq!(
        actions(&logged),
        [
            "analytics.report_export_requested",
            "analytics.report_export_downloaded"
        ]
    );
    assert_eq!(logged[0].1["class"], "internal");
    assert_eq!(logged[1].1["run_id"], made.1.public_id);
    // Nobody is told of a count.
    assert!(told_to(TRUSTED).await.is_empty());
}

#[laravel::test(app = create)]
async fn confidential_requires_purpose_and_approval_only_when_tenant_setting_on(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let made = ready(&world, ASKER, confidential()).await;

    // People's rows are not asked for without saying what for.
    for blank in [None, Some(""), Some("   ")] {
        assert_eq!(
            ask(&world, ASKER, &made, blank, ExportFormat::Csv).await,
            Err(ExportRefusal::PurposeRequired)
        );
    }
    let long = "x".repeat(201);
    assert_eq!(
        ask(&world, ASKER, &made, Some(&long), ExportFormat::Csv).await,
        Err(ExportRefusal::PurposeTooLong)
    );
    assert!(rows().await.is_empty());
    assert!(trail().await.is_empty());

    // The tenant has not asked for an approval: the grant is there at once.
    let granted = ask(&world, ASKER, &made, Some("Audit internal"), ExportFormat::Csv)
        .await
        .unwrap();
    assert_eq!(granted.class, Classification::Confidential);
    assert_eq!(granted.state(laravel::now().timestamp()), GrantState::Approved);
    assert_eq!(granted.purpose, "Audit internal");

    // Then it has.
    let tenant = tenant_row().await;
    in_tenant("maju-jaya", async || {
        let settings = Settings {
            confidential_needs_approval: true,
            ..Settings::default()
        };
        PostgresSettingsRepository
            .save(TenantScope::of(&tenant), &settings)
            .await
            .unwrap();
    })
    .await;
    let waiting = ask(&world, ASKER, &made, Some("Audit internal"), ExportFormat::Csv)
        .await
        .unwrap();
    assert_eq!(waiting.state(laravel::now().timestamp()), GrantState::Pending);
    assert_eq!(
        take(&world, ASKER, &made, waiting.id).await.err(),
        Some(ExportRefusal::NotApproved)
    );
    rule(&world, APPROVER, &made, waiting.id, Ruling::Approve)
        .await
        .unwrap();
    assert!(take(&world, ASKER, &made, waiting.id).await.is_ok());

    // Someone who may look and not export is not given people's rows.
    let viewer = ready(&world, KEEPER, confidential()).await;
    assert_eq!(
        ask(&world, KEEPER, &viewer, Some("Ingin tahu"), ExportFormat::Csv).await,
        Err(ExportRefusal::NotAllowed)
    );
}

#[laravel::test(app = create)]
async fn sensitive_requires_purpose_and_approval(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let made = ready(&world, ASKER, sensitive()).await;

    assert_eq!(
        ask(&world, ASKER, &made, None, ExportFormat::Csv).await,
        Err(ExportRefusal::PurposeRequired)
    );
    let waiting = ask(&world, ASKER, &made, Some("Rapat direksi"), ExportFormat::Csv)
        .await
        .unwrap();
    assert_eq!(waiting.class, Classification::Sensitive);
    assert_eq!(waiting.state(laravel::now().timestamp()), GrantState::Pending);
    assert_eq!(waiting.expires_at, None);
    // Nobody has agreed: nothing to take, and it is written down that it was tried.
    assert_eq!(
        take(&world, ASKER, &made, waiting.id).await.err(),
        Some(ExportRefusal::NotApproved)
    );
    let logged = trail().await;
    assert_eq!(
        actions(&logged),
        ["analytics.report_export_requested", "analytics.report_export_refused"]
    );
    assert_eq!(logged[1].1["reason"], "not_approved");

    // Whoever may agree is told, and the one who asked is told what came of it.
    let told = told_to(APPROVER).await;
    assert_eq!(told.len(), 1);
    assert!(told[0].0.contains("Rapat direksi"), "{told:?}");
    // The others, who may export or read the trail but not agree, are not asked.
    assert!(told_to(EXPORTER).await.is_empty() && told_to(KEEPER).await.is_empty());

    let granted = rule(&world, APPROVER, &made, waiting.id, Ruling::Approve)
        .await
        .unwrap();
    assert_eq!(granted.state(laravel::now().timestamp()), GrantState::Approved);
    assert_eq!(granted.decided_by_sub.as_deref(), Some(APPROVER));
    assert_eq!(granted.expires_at, Some(laravel::now().timestamp() + 24.hours()));
    assert!(told_to(APPROVER).await.iter().all(|(_, dealt)| *dealt));
    assert!(
        told_to(ASKER)
            .await
            .iter()
            .any(|(title, _)| title.contains("disetujui"))
    );
    assert!(take(&world, ASKER, &made, waiting.id).await.is_ok());
}

#[laravel::test(app = create)]
async fn requester_cannot_approve_own_request(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    // The asker holds everything an approver would.
    hold(
        ASKER,
        &[
            permission::ANALYTICS_VIEW,
            permission::ANALYTICS_EXPORT,
            permission::EMPLOYEES_SENSITIVE,
        ],
    )
    .await;
    let made = ready(&world, ASKER, sensitive()).await;
    let waiting = ask(&world, ASKER, &made, Some("Rapat direksi"), ExportFormat::Csv)
        .await
        .unwrap();
    // Nobody besides the asker may agree: the ones who manage access are told, not the asker.
    assert!(
        told_to(ASKER).await.is_empty() || told_to(ASKER).await.iter().all(|(title, _)| !title.contains("meminta"))
    );

    for ruling in [Ruling::Approve, Ruling::Reject] {
        assert_eq!(
            rule(&world, ASKER, &made, waiting.id, ruling).await,
            Err(ExportRefusal::OwnRequest)
        );
    }
    assert_eq!(rows().await[0].decision, "pending");
    assert_eq!(
        take(&world, ASKER, &made, waiting.id).await.err(),
        Some(ExportRefusal::NotApproved)
    );
    assert!(!actions(&trail().await).contains(&"analytics.report_export_approved"));
}

#[laravel::test(app = create)]
async fn approver_must_hold_sensitive_and_export(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let made = ready(&world, ASKER, sensitive()).await;
    let waiting = ask(&world, ASKER, &made, Some("Rapat direksi"), ExportFormat::Csv)
        .await
        .unwrap();

    // Export without the trust with the numbers; the trust without the right to export; neither.
    for sub in [EXPORTER, TRUSTED, KEEPER, "sub-timur"] {
        assert_eq!(
            rule(&world, sub, &made, waiting.id, Ruling::Approve).await,
            Err(ExportRefusal::NotApprover),
            "{sub}"
        );
    }
    assert_eq!(rows().await[0].decision, "pending");
    assert!(rows().await[0].decided_by_sub.is_none());

    // Trust lost between asking and agreeing.
    hold(APPROVER, &[permission::ANALYTICS_VIEW, permission::ANALYTICS_EXPORT]).await;
    assert_eq!(
        rule(&world, APPROVER, &made, waiting.id, Ruling::Approve).await,
        Err(ExportRefusal::NotApprover)
    );
    hold(
        APPROVER,
        &[
            permission::ANALYTICS_VIEW,
            permission::ANALYTICS_EXPORT,
            permission::EMPLOYEES_SENSITIVE,
        ],
    )
    .await;
    assert!(rule(&world, APPROVER, &made, waiting.id, Ruling::Approve).await.is_ok());
    // Decided once.
    assert_eq!(
        rule(&world, APPROVER, &made, waiting.id, Ruling::Reject).await,
        Err(ExportRefusal::AlreadyDecided)
    );
    assert_eq!(
        rule(&world, APPROVER, &made, waiting.id, Ruling::Approve).await,
        Err(ExportRefusal::AlreadyDecided)
    );
}

#[laravel::test(app = create)]
async fn a_rejected_request_gives_nothing(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let made = ready(&world, ASKER, sensitive()).await;
    let waiting = ask(&world, ASKER, &made, Some("Rapat direksi"), ExportFormat::Csv)
        .await
        .unwrap();

    let refused = rule(&world, APPROVER, &made, waiting.id, Ruling::Reject).await.unwrap();

    assert_eq!(refused.state(laravel::now().timestamp()), GrantState::Rejected);
    assert_eq!(
        take(&world, ASKER, &made, waiting.id).await.err(),
        Some(ExportRefusal::Rejected)
    );
    assert!(told_to(ASKER).await.iter().any(|(title, _)| title.contains("ditolak")));
    let logged = trail().await;
    assert_eq!(
        actions(&logged),
        [
            "analytics.report_export_requested",
            "analytics.report_export_rejected",
            "analytics.report_export_refused"
        ]
    );
    assert_eq!(rows().await[0].download_count, 0);
}

// What a grant gives.

#[laravel::test(app = create)]
async fn grant_expires_after_24_hours_and_second_download_is_refused(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;

    // Once.
    let first = take(&world, ASKER, &made, granted.id).await.unwrap();
    assert!(!first.bytes.is_empty());
    assert_eq!(first.grant.download_count, 1);
    assert_eq!(
        take(&world, ASKER, &made, granted.id).await.err(),
        Some(ExportRefusal::Spent)
    );
    assert_eq!(rows().await[0].download_count, 1);
    let logged = trail().await;
    assert_eq!(
        actions(&logged),
        [
            "analytics.report_export_requested",
            "analytics.report_export_approved",
            "analytics.report_export_downloaded",
            "analytics.report_export_refused"
        ]
    );
    assert_eq!(logged[3].1["reason"], "spent");
    assert_eq!(logged[3].1["run_id"], made.1.public_id);

    // Not within a day, and then not after it: the grant of the unused one lapses.
    let other = ask(&world, ASKER, &made, Some("Rapat lagi"), ExportFormat::Csv)
        .await
        .unwrap();
    rule(&world, APPROVER, &made, other.id, Ruling::Approve).await.unwrap();
    app.travel(1439.minutes());
    let late = ask(&world, ASKER, &made, Some("Rapat ketiga"), ExportFormat::Csv)
        .await
        .unwrap();
    rule(&world, APPROVER, &made, late.id, Ruling::Approve).await.unwrap();
    assert!(take(&world, ASKER, &made, other.id).await.is_ok());

    app.travel(25.hours());
    assert_eq!(
        take(&world, ASKER, &made, late.id).await.err(),
        Some(ExportRefusal::Expired)
    );
    let logged = trail().await;
    assert_eq!(logged.last().unwrap().0, "analytics.report_export_refused");
    assert_eq!(logged.last().unwrap().1["reason"], "expired");
    assert_eq!(rows().await.last().unwrap().download_count, 0);
}

#[laravel::test(app = create)]
async fn a_grant_is_used_up_by_one_claim_however_many_try(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (_, granted) = approved(&world).await;
    let tenant = tenant_row().await;
    let scope = TenantScope::of(&tenant);
    let now = laravel::now().timestamp();

    let claims = in_tenant("maju-jaya", async || {
        let mut claims = Vec::new();
        for _ in 0..3 {
            claims.push(
                PostgresGrantRepository
                    .claim_download(scope, granted.id, now)
                    .await
                    .unwrap(),
            );
        }

        claims
    })
    .await;

    assert_eq!(claims, [true, false, false]);
    assert_eq!(rows().await[0].download_count, 1);

    // A claim is not let through when the grant is not approved, past its time, or taken back.
    let waiting = in_tenant("maju-jaya", async || {
        PostgresGrantRepository
            .add(
                scope,
                NewGrant {
                    run_id: granted.run_id,
                    requested_by_sub: ASKER.to_owned(),
                    purpose: "x".to_owned(),
                    format: ExportFormat::Csv,
                    class: Classification::Sensitive,
                    verdict: Verdict::Pending,
                    decided_by_sub: None,
                    expires_at: None,
                    watermark: "w".to_owned(),
                },
            )
            .await
            .unwrap()
    })
    .await;
    let outcome = in_tenant("maju-jaya", async || {
        let repository = PostgresGrantRepository;
        let pending = repository.claim_download(scope, waiting.id, now).await.unwrap();
        repository
            .decide(scope, waiting.id, APPROVER, Verdict::Approved, Some(now + 24.hours()))
            .await
            .unwrap();
        let late = repository
            .claim_download(scope, waiting.id, now + 25.hours())
            .await
            .unwrap();
        let revoked = repository.revoke(scope, waiting.id, now).await.unwrap();
        let after = repository.claim_download(scope, waiting.id, now).await.unwrap();

        (pending, late, revoked, after)
    })
    .await;
    assert_eq!(outcome, (false, false, true, false));
}

#[laravel::test(app = create)]
async fn file_carries_watermark_with_name_email_time_purpose_run_id_and_token(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;

    let taken = take(&world, ASKER, &made, granted.id).await.unwrap();

    let file = text(&taken);
    let first = file.lines().next().unwrap();
    for must in [
        "Sari",
        "sari@example.test",
        "14-12-2026 10:00 WIB",
        "Rapat direksi",
        made.1.public_id.as_str(),
    ] {
        assert!(first.contains(must), "{must} is not in {first}");
    }
    // The token printed is the one the row keeps, and no other grant has it.
    let token = rows().await[0].watermark.clone().expect("a token");
    assert_eq!(token.len(), 32);
    assert!(first.contains(&token), "{first}");
    assert_eq!(taken.grant.watermark, token);
    let more = ask(&world, ASKER, &made, Some("Lagi"), ExportFormat::Csv)
        .await
        .unwrap();
    assert_ne!(more.watermark, token);
    // The rows come after, as the run made them, and a name that starts a formula still does not.
    assert!(file.contains("number,name"));
    assert!(file.contains("'=HYPERLINK"));
    assert!(!file.lines().any(|line| line.contains(",=HYPERLINK")));
}

#[laravel::test(app = create)]
async fn the_notice_of_someone_whose_name_starts_a_formula_is_made_safe(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    in_tenant("maju-jaya", async || {
        update!(User::query().filter(User::sub.eq(ASKER)) { name: "=HYPERLINK(\"http://x\")" })
            .await
            .unwrap();
    })
    .await;
    let (made, granted) = approved(&world).await;

    let taken = take(&world, ASKER, &made, granted.id).await.unwrap();

    let file = text(&taken);
    let first = file.lines().next().unwrap();
    assert!(!first.starts_with(['=', '+', '-', '@']), "{first}");
}

#[laravel::test(app = create)]
async fn every_format_carries_the_same_mark(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let made = ready(&world, ASKER, sensitive()).await;
    let mut tokens = Vec::new();
    for format in [ExportFormat::Csv, ExportFormat::Xlsx, ExportFormat::Pdf] {
        let asked = ask(&world, ASKER, &made, Some("Rapat direksi"), format).await.unwrap();
        rule(&world, APPROVER, &made, asked.id, Ruling::Approve).await.unwrap();

        let taken = take(&world, ASKER, &made, asked.id).await.unwrap();

        assert_eq!(taken.format, format);
        let readable: String = taken.bytes.iter().map(|byte| *byte as char).collect();
        match format {
            ExportFormat::Xlsx => assert!(taken.bytes.starts_with(b"PK")),
            ExportFormat::Pdf => assert!(readable.starts_with("%PDF")),
            ExportFormat::Csv => assert!(readable.contains("number,name")),
        }
        if format != ExportFormat::Xlsx {
            assert!(readable.contains(&taken.grant.watermark), "{format:?}");
        }
        tokens.push(taken.grant.watermark.clone());
    }
    tokens.sort();
    tokens.dedup();
    assert_eq!(tokens.len(), 3);
}

#[laravel::test(app = create)]
async fn suspended_or_deleted_requester_grant_is_void_at_download(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let made = ready(&world, ASKER, sensitive()).await;
    let mut grants = Vec::new();
    for _ in 0..4 {
        let asked = ask(&world, ASKER, &made, Some("Rapat direksi"), ExportFormat::Csv)
            .await
            .unwrap();
        grants.push(
            rule(&world, APPROVER, &made, asked.id, Ruling::Approve)
                .await
                .unwrap()
                .id,
        );
    }

    // Suspended by the platform.
    in_tenant("maju-jaya", async || suspends(ASKER).await).await;
    assert_eq!(
        take(&world, ASKER, &made, grants[0]).await.err(),
        Some(ExportRefusal::AccountVoid)
    );
    // Back again: the grant was not used up by being refused.
    in_tenant("maju-jaya", async || {
        update!(User::query().filter(User::sub.eq(ASKER)) { suspended: false })
            .await
            .unwrap();
    })
    .await;
    // Deleted.
    in_tenant("maju-jaya", async || {
        update!(User::query().filter(User::sub.eq(ASKER)) { deleted_at: Some(laravel::now().timestamp()) })
            .await
            .unwrap();
    })
    .await;
    assert_eq!(
        take(&world, ASKER, &made, grants[1]).await.err(),
        Some(ExportRefusal::AccountVoid)
    );
    in_tenant("maju-jaya", async || {
        update!(User::query().filter(User::sub.eq(ASKER)) { deleted_at: None::<Timestamp> })
            .await
            .unwrap();
    })
    .await;
    // Taken out of the company.
    in_tenant("maju-jaya", async || let_out(ASKER).await).await;
    assert_eq!(
        take(&world, ASKER, &made, grants[2]).await.err(),
        Some(ExportRefusal::AccountVoid)
    );
    // Still in, but no longer allowed to export.
    let tenant = tenant_row().await;
    in_tenant("maju-jaya", async || {
        update!(crate::shared::tenancy::TenantUser::query()
            .filter(crate::shared::tenancy::TenantUser::tenant_id.eq(tenant.id)) {
            revoked_at: None::<Timestamp>,
        })
        .await
        .unwrap();
    })
    .await;
    hold(ASKER, &[permission::ANALYTICS_VIEW, permission::EMPLOYEES_VIEW]).await;
    assert_eq!(
        take(&world, ASKER, &made, grants[3]).await.err(),
        Some(ExportRefusal::PermissionLost)
    );

    // Every refusal is written down, and none used a grant up.
    let logged = trail().await;
    let reasons: Vec<&str> = logged
        .iter()
        .filter(|(action, _)| action == "analytics.report_export_refused")
        .map(|(_, meta)| meta["reason"].as_str().unwrap())
        .collect();
    assert_eq!(
        reasons,
        ["account_void", "account_void", "account_void", "permission_lost"]
    );
    assert!(rows().await.iter().all(|row| row.download_count == 0));
    // With the right restored, the grant is good again: it was never used.
    hold(
        ASKER,
        &[
            permission::ANALYTICS_VIEW,
            permission::ANALYTICS_EXPORT,
            permission::EMPLOYEES_VIEW,
        ],
    )
    .await;
    assert!(take(&world, ASKER, &made, grants[3]).await.is_ok());
}

#[laravel::test(app = create)]
async fn a_grant_taken_back_gives_nothing(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let made = ready(&world, ASKER, sensitive()).await;
    let mut ids = Vec::new();
    for _ in 0..3 {
        let asked = ask(&world, ASKER, &made, Some("Rapat direksi"), ExportFormat::Csv)
            .await
            .unwrap();
        ids.push(
            rule(&world, APPROVER, &made, asked.id, Ruling::Approve)
                .await
                .unwrap()
                .id,
        );
    }

    // Not by someone with no say, not by the asker; by the one who agreed, and by the one who keeps the trail.
    for sub in [EXPORTER, TRUSTED, ASKER] {
        assert_eq!(
            rule(&world, sub, &made, ids[0], Ruling::Revoke).await,
            Err(ExportRefusal::NotApprover),
            "{sub}"
        );
    }
    let revoked = rule(&world, APPROVER, &made, ids[0], Ruling::Revoke).await.unwrap();
    assert_eq!(revoked.state(laravel::now().timestamp()), GrantState::Revoked);
    assert!(rule(&world, KEEPER, &made, ids[1], Ruling::Revoke).await.is_ok());
    // Once.
    assert_eq!(
        rule(&world, APPROVER, &made, ids[0], Ruling::Revoke).await,
        Err(ExportRefusal::NotRevocable)
    );
    assert_eq!(
        take(&world, ASKER, &made, ids[0]).await.err(),
        Some(ExportRefusal::Revoked)
    );
    assert_eq!(
        take(&world, ASKER, &made, ids[1]).await.err(),
        Some(ExportRefusal::Revoked)
    );
    // Nor what was used up.
    take(&world, ASKER, &made, ids[2]).await.unwrap();
    assert_eq!(
        rule(&world, APPROVER, &made, ids[2], Ruling::Revoke).await,
        Err(ExportRefusal::NotRevocable)
    );
    let logged = trail().await;
    assert_eq!(
        logged
            .iter()
            .filter(|(action, _)| action == "analytics.report_export_revoked")
            .count(),
        2
    );
    assert!(rows().await[0].revoked_at.is_some());
}

#[laravel::test(app = create)]
async fn a_run_whose_file_is_gone_or_that_is_not_over_cannot_be_exported(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;
    let tenant = tenant_row().await;
    let scope = TenantScope::of(&tenant);

    // A run that failed, and one that is only queued, have nothing to give.
    for status in [RunStatus::Failed, RunStatus::Queued] {
        let other = ready(&world, ASKER, sensitive()).await;
        in_tenant("maju-jaya", async || {
            update!(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::query()
                .filter(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::id.eq(other.1.id)) {
                status: status.as_str().to_owned(),
                output_file: None::<String>,
            })
            .await
            .unwrap();
        })
        .await;
        assert_eq!(
            ask(&world, ASKER, &other, Some("Rapat"), ExportFormat::Csv).await,
            Err(ExportRefusal::NotReady)
        );
    }
    // A preview has no file either.
    let preview = ready(&world, ASKER, sensitive()).await;
    in_tenant("maju-jaya", async || {
        update!(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::query()
            .filter(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::id.eq(preview.1.id)) {
            kind: RunKind::Preview.as_str().to_owned(),
        })
        .await
        .unwrap();
    })
    .await;
    assert_eq!(
        ask(&world, ASKER, &preview, Some("Rapat"), ExportFormat::Csv).await,
        Err(ExportRefusal::NotReady)
    );

    // The file is cleared away after the grant was given: nothing to hand over, and the grant stays unused.
    let path = made.1.output_file.clone().unwrap();
    in_tenant("maju-jaya", async || {
        SealedOutputs.remove(&path).await.unwrap();
        PostgresRunRepository.expire(scope, made.1.id).await.unwrap();
    })
    .await;
    assert_eq!(
        take(&world, ASKER, &made, granted.id).await.err(),
        Some(ExportRefusal::FileGone)
    );
    assert_eq!(rows().await[0].download_count, 0);
    assert_eq!(trail().await.last().unwrap().1["reason"], "file_gone");
}

// A file that cannot be read is not a file that was cleared away.

#[laravel::test(app = create)]
async fn a_file_that_is_there_and_cannot_be_read_is_not_said_to_be_gone(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let disk = storage::disk("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;
    let path = made.1.output_file.clone().unwrap();
    let before = trail().await.len();
    // Something other than what the application sealed lies where the file was kept.
    disk.put(&path, "not what was sealed").await.unwrap();

    let actor = user(ASKER).await;
    let taken = in_tenant("maju-jaya", async || {
        let command = TakeExport {
            report_id: made.0.definition.public_id.clone(),
            run_id: made.1.public_id.clone(),
            export_id: granted.id,
        };

        export_reports::take(&ports(), &world.tenant, &actor, command).await
    })
    .await;

    // A fault of the house, said as one; no line in the trail that says the file was cleared; the grant kept.
    assert!(taken.is_err(), "{taken:?}");
    assert_eq!(trail().await.len(), before);
    assert_eq!(rows().await[0].download_count, 0);

    // The file really gone while the run still names it is what the sentence says.
    disk.delete(&path).await.unwrap();
    assert_eq!(
        take(&world, ASKER, &made, granted.id).await.err(),
        Some(ExportRefusal::FileGone)
    );
    assert_eq!(trail().await.last().unwrap().1["reason"], "file_gone");
}

// What the trail and the bell say.

#[laravel::test(app = create)]
async fn the_trail_names_the_run_and_the_grant_and_holds_no_value(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;
    take(&world, ASKER, &made, granted.id).await.unwrap();

    let logged = trail().await;

    for (action, meta) in &logged {
        assert_eq!(meta["run_id"], made.1.public_id, "{action}");
        assert_eq!(meta["export"], granted.id, "{action}");
        let all = meta.to_string();
        for value in ["Dewi Lestari", "HYPERLINK", "tenants/", "E-1"] {
            assert!(!all.contains(value), "{action}: {all}");
        }
    }
    let downloaded = &logged[2].1;
    assert_eq!(downloaded["class"], "sensitive");
    assert_eq!(downloaded["format"], "csv");
    assert_eq!(downloaded["rows"], 2);
    assert_eq!(downloaded["purpose"], "Rapat direksi");
    // The mark of the file is not in the trail either: it is for tracing a copy, not for reading.
    assert!(!downloaded.to_string().contains(&granted.watermark));
    let actor = in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("analytics.report_export_downloaded"))
            .first()
            .await
            .unwrap()
            .unwrap()
            .actor_sub
    })
    .await;
    assert_eq!(actor.as_deref(), Some(ASKER));
}

#[laravel::test(app = create)]
async fn alert_goes_to_audit_view_holders_on_sensitive_download_second_attempt_and_after_hours(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;

    // Within the working day (10:00 in the company), a sensitive file is taken: those who watch are told.
    let (made, granted) = approved(&world).await;
    assert!(told_to(TRUSTED).await.is_empty());
    take(&world, ASKER, &made, granted.id).await.unwrap();
    let told = told_to(TRUSTED).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].0.contains("diunduh"), "{told:?}");
    assert!(rows().await[0].alerted_at.is_some());
    // Not the one who took it, not the one who agreed, not the one who may only export.
    for sub in [ASKER, APPROVER, EXPORTER, KEEPER] {
        assert!(
            told_to(sub).await.iter().all(|(title, _)| !title.contains("diunduh")),
            "{sub}"
        );
    }

    // A second try is refused, and they are told of that too.
    assert_eq!(
        take(&world, ASKER, &made, granted.id).await.err(),
        Some(ExportRefusal::Spent)
    );
    let told = told_to(TRUSTED).await;
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[1].0.contains("kedua"), "{told:?}");

    // A file about people, taken in the evening (21:00 in the company), is told of even if it is not money.
    let people = ready(&world, ASKER, confidential()).await;
    let evening = ask(&world, ASKER, &people, Some("Lembur"), ExportFormat::Csv)
        .await
        .unwrap();
    app.travel_to("2026-12-14T14:00:00Z".parse::<Timestamp>().unwrap());
    take(&world, ASKER, &people, evening.id).await.unwrap();
    let told = told_to(TRUSTED).await;
    assert_eq!(told.len(), 3, "{told:?}");
    assert!(told[2].0.contains("luar jam kerja"), "{told:?}");

    // The same in the morning, and a count at any hour, say nothing.
    let morning = ask(&world, ASKER, &people, Some("Pagi"), ExportFormat::Csv)
        .await
        .unwrap();
    app.travel_to("2026-12-15T03:00:00Z".parse::<Timestamp>().unwrap());
    take(&world, ASKER, &people, morning.id).await.unwrap();
    let count = ready(&world, ASKER, internal()).await;
    let night = ask(&world, ASKER, &count, None, ExportFormat::Csv).await.unwrap();
    app.travel_to("2026-12-15T16:00:00Z".parse::<Timestamp>().unwrap());
    take(&world, ASKER, &count, night.id).await.unwrap();
    assert_eq!(told_to(TRUSTED).await.len(), 3);
}

#[laravel::test(app = create)]
async fn the_alert_for_a_file_taken_after_hours_follows_the_working_day_the_tenant_set(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let scope = TenantScope::of(&world.tenant);
    let people = ready(&world, ASKER, confidential()).await;
    let evening = ask(&world, ASKER, &people, Some("Lembur"), ExportFormat::Csv)
        .await
        .unwrap();
    let later = ask(&world, ASKER, &people, Some("Lagi"), ExportFormat::Csv)
        .await
        .unwrap();

    // 21:00 in the company is inside a working day that runs until ten at night.
    let until_ten = AccessWatch {
        hours: WorkingHours {
            from: 8,
            until: 22,
            weekend_rest: true,
        },
        ..AccessWatch::default()
    };
    in_tenant("maju-jaya", async || {
        PostgresSettingsRepository.save_watch(scope, &until_ten).await.unwrap();
    })
    .await;
    app.travel_to("2026-12-14T14:00:00Z".parse::<Timestamp>().unwrap());
    take(&world, ASKER, &people, evening.id).await.unwrap();
    assert!(told_to(TRUSTED).await.is_empty(), "{:?}", told_to(TRUSTED).await);

    // And outside one that ends at eight in the evening.
    let until_eight = AccessWatch {
        hours: WorkingHours {
            until: 20,
            ..until_ten.hours
        },
        ..until_ten
    };
    in_tenant("maju-jaya", async || {
        PostgresSettingsRepository
            .save_watch(scope, &until_eight)
            .await
            .unwrap();
    })
    .await;
    take(&world, ASKER, &people, later.id).await.unwrap();
    let told = told_to(TRUSTED).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].0.contains("luar jam kerja"), "{told:?}");
}

#[laravel::test(app = create)]
async fn no_audit_event_no_file(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;
    let actor = user(ASKER).await;
    let command = TakeExport {
        report_id: made.0.definition.public_id.clone(),
        run_id: made.1.public_id.clone(),
        export_id: granted.id,
    };

    break_audit("maju-jaya", true);
    let result = in_tenant("maju-jaya", async || {
        export_reports::take(&ports(), &world.tenant, &actor, command.clone()).await
    })
    .await;
    break_audit("maju-jaya", false);

    // Failed outright, and the grant was not counted: the file never left.
    assert!(result.is_err());
    assert_eq!(rows().await[0].download_count, 0);
    assert!(!actions(&trail().await).contains(&"analytics.report_export_downloaded"));
    // Once the trail writes again, the same grant gives the file, with its line.
    let again = take(&world, ASKER, &made, granted.id).await.unwrap();
    assert!(!again.bytes.is_empty());
    assert!(actions(&trail().await).contains(&"analytics.report_export_downloaded"));
}

#[laravel::test(app = create)]
async fn no_audit_event_no_request(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let actor = user(ASKER).await;

    // A request is not kept either when its line cannot be written.
    let other = ready(&world, ASKER, sensitive()).await;
    let before = rows().await.len();
    break_audit("maju-jaya", true);
    let failed = in_tenant("maju-jaya", async || {
        let command = RequestExport {
            report_id: other.0.definition.public_id.clone(),
            run_id: other.1.public_id.clone(),
            purpose: Some("Rapat".to_owned()),
            format: ExportFormat::Csv,
        };

        export_reports::request(&ports(), &world.tenant, &actor, command).await
    })
    .await;
    break_audit("maju-jaya", false);
    assert!(
        failed.is_err(),
        "{:?}",
        failed
            .as_ref()
            .map(|inner| inner.as_ref().map(|g| g.id).map_err(|r| r.code()))
    );
    assert_eq!(rows().await.len(), before);
}

// Who sees what.

#[laravel::test(app = create)]
async fn a_grant_belongs_to_the_one_who_asked_and_to_the_run_it_names(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;
    let other = ready(&world, ASKER, sensitive()).await;

    // Someone else's grant, even the one who agreed to it, is not theirs to take.
    for sub in [APPROVER, EXPORTER, KEEPER, TRUSTED] {
        assert_eq!(
            take(&world, sub, &made, granted.id).await.err(),
            Some(ExportRefusal::NotFound),
            "{sub}"
        );
    }
    // Nor under another run's address, another report's, or one made up.
    assert_eq!(
        take(&world, ASKER, &other, granted.id).await.err(),
        Some(ExportRefusal::NotFound)
    );
    let mixed = (other.0.clone(), made.1.clone());
    assert_eq!(
        take(&world, ASKER, &mixed, granted.id).await.err(),
        Some(ExportRefusal::NotFound)
    );
    assert_eq!(
        take(&world, ASKER, &made, granted.id + 1000).await.err(),
        Some(ExportRefusal::NotFound)
    );
    assert_eq!(
        rule(&world, APPROVER, &other, granted.id, Ruling::Revoke).await,
        Err(ExportRefusal::NotFound)
    );
    // Someone else's run cannot be asked for.
    assert_eq!(
        ask(&world, EXPORTER, &made, Some("Rapat"), ExportFormat::Csv).await,
        Err(ExportRefusal::NotFound)
    );
    // None of that was a download, and none of it is in the trail of a grant that is not theirs.
    assert_eq!(rows().await[0].download_count, 0);
    assert!(!actions(&trail().await).contains(&"analytics.report_export_refused"));
}

#[laravel::test(app = create)]
async fn isolation(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    let (made, granted) = approved(&world).await;
    let sentosa = match Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
        .await
        .unwrap()
    {
        Some(tenant) => tenant,
        None => create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "sentosa",
        })
        .await
        .unwrap(),
    };
    // Another tenant's grant in this very database, on this very run number, by the same person, approved.
    let alien = in_tenant("maju-jaya", async || {
        PostgresGrantRepository
            .add(
                TenantScope::of(&sentosa),
                NewGrant {
                    run_id: made.1.id,
                    requested_by_sub: ASKER.to_owned(),
                    purpose: "Rapat".to_owned(),
                    format: ExportFormat::Csv,
                    class: Classification::Sensitive,
                    verdict: Verdict::Approved,
                    decided_by_sub: Some(APPROVER.to_owned()),
                    expires_at: Some(laravel::now().timestamp() + 24.hours()),
                    watermark: "alien".to_owned(),
                },
            )
            .await
            .unwrap()
    })
    .await;
    let tenant = tenant_row().await;

    let seen = in_tenant("maju-jaya", async || {
        let repository = PostgresGrantRepository;
        (
            repository.find(TenantScope::of(&tenant), alien.id).await.unwrap(),
            repository.find(TenantScope::of(&sentosa), alien.id).await.unwrap(),
            repository.find(TenantScope::of(&tenant), granted.id).await.unwrap(),
            repository.find(TenantScope::of(&sentosa), granted.id).await.unwrap(),
        )
    })
    .await;
    assert!(seen.0.is_none() && seen.1.is_some() && seen.2.is_some() && seen.3.is_none());
    // Taking, deciding, or taking back what another tenant wrote is not found, and nothing of it is changed.
    assert_eq!(
        take(&world, ASKER, &made, alien.id).await.err(),
        Some(ExportRefusal::NotFound)
    );
    assert_eq!(
        rule(&world, APPROVER, &made, alien.id, Ruling::Revoke).await,
        Err(ExportRefusal::NotFound)
    );
    let kept = in_tenant("maju-jaya", async || {
        PostgresGrantRepository
            .find(TenantScope::of(&sentosa), alien.id)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!((kept.download_count, kept.revoked_at), (0, None));
    // And a claim in this tenant's name does not count against the other's grant.
    let claimed = in_tenant("maju-jaya", async || {
        PostgresGrantRepository
            .claim_download(TenantScope::of(&tenant), alien.id, laravel::now().timestamp())
            .await
            .unwrap()
    })
    .await;
    assert!(!claimed);
}

#[laravel::test(app = create)]
async fn old_rows_default_to_identity_kind(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    // A request for the file of identity numbers as it was written before there were grants.
    let tenant = tenant_row().await;
    let old = in_tenant("maju-jaya", async || {
        create!(IdentityRequestRow {
            tenant_id: tenant.id,
            requested_by_sub: ASKER,
            purpose: "Pelaporan BPJS",
            format: "csv",
            decision: crate::domains::employees::Decision::Approved,
            expires_at: Some(laravel::now().timestamp() + 24.hours()),
        })
        .await
        .unwrap()
    })
    .await;

    let row = in_tenant("maju-jaya", async || {
        AnalyticsExportRequest::query()
            .filter(AnalyticsExportRequest::id.eq(old.id))
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;

    assert_eq!(row.kind, "identity");
    assert_eq!((row.max_downloads, row.download_count), (1, 0));
    assert!(row.report_run_id.is_none() && row.watermark.is_none() && row.classification.is_none());
    assert!(row.revoked_at.is_none() && row.alerted_at.is_none());
    // The grants do not see it: not to take, to decide, or to take back.
    let made = ready(&world, ASKER, sensitive()).await;
    assert_eq!(
        take(&world, ASKER, &made, old.id).await.err(),
        Some(ExportRefusal::NotFound)
    );
    assert_eq!(
        rule(&world, APPROVER, &made, old.id, Ruling::Approve).await,
        Err(ExportRefusal::NotFound)
    );
    let found = in_tenant("maju-jaya", async || {
        PostgresGrantRepository
            .find(TenantScope::of(&tenant), old.id)
            .await
            .unwrap()
    })
    .await;
    assert!(found.is_none());
    assert!(rows().await.is_empty());

    // Nor does the repository write to it, whatever the condition of the row: a waiting identity
    // request is not decided here, and an approved one is neither taken back nor counted.
    let waiting = in_tenant("maju-jaya", async || {
        create!(IdentityRequestRow {
            tenant_id: tenant.id,
            requested_by_sub: ASKER,
            purpose: "Pelaporan pajak",
            format: "csv",
            decision: crate::domains::employees::Decision::Pending,
        })
        .await
        .unwrap()
    })
    .await;
    let scope = TenantScope::of(&tenant);
    let touched = in_tenant("maju-jaya", async || {
        let repository = PostgresGrantRepository;
        let now = laravel::now().timestamp();

        (
            repository
                .decide(scope, waiting.id, APPROVER, Verdict::Approved, Some(now + 24.hours()))
                .await
                .unwrap(),
            repository.revoke(scope, old.id, now).await.unwrap(),
            repository.claim_download(scope, old.id, now).await.unwrap(),
        )
    })
    .await;
    assert_eq!(touched, (false, false, false));
    let after = in_tenant("maju-jaya", async || {
        AnalyticsExportRequest::query()
            .filter(AnalyticsExportRequest::id.is_in(vec![old.id, waiting.id]))
            .order_by(AnalyticsExportRequest::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(after.len(), 2);
    assert!(
        after
            .iter()
            .all(|row| row.kind == "identity" && row.download_count == 0 && row.revoked_at.is_none())
    );
    assert_eq!(after[1].decision, "pending");
    assert!(after[1].decided_by_sub.is_none());
}

// The API.

const CALLERS: [&str; 5] = [ASKER, APPROVER, EXPORTER, TRUSTED, KEEPER];

fn exports_of(made: &(Report, Run)) -> String {
    format!(
        "/reports/{}/runs/{}/exports",
        made.0.definition.public_id, made.1.public_id
    )
}

#[laravel::test(app = create)]
async fn api_asks_decides_and_gives_the_file_once(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let world = world(&app, &platform).await;
    drop(web);
    let _api = bearers_of(&CALLERS);
    staff().await;
    let made = ready(&world, ASKER, sensitive()).await;
    let address = exports_of(&made);
    let body = json!({ "format": "csv", "purpose": "Rapat direksi" });

    // No key, no request.
    let bare = app
        .post(format!("/api/v1/hrms{address}"))
        .token(crate::testing::fixtures::token_of(ASKER))
        .header("accept", "application/json")
        .json(body.clone())
        .await;
    bare.assert_status(422);
    assert_eq!(api::body(&bare)["error"]["code"], "idempotency_key_required");

    let asked = api::post(&app, ASKER, &address, "ask-1", body.clone()).await;
    asked.assert_status(201);
    let again = api::post(&app, ASKER, &address, "ask-1", body.clone()).await;
    again.assert_status(201);
    assert_eq!(api::body(&asked)["data"], api::body(&again)["data"]);
    assert_eq!(rows().await.len(), 1);
    let data = &api::body(&asked)["data"];
    let id = data["id"].as_u64().unwrap();
    assert_eq!(data["status"], "pending");
    assert_eq!(data["class"], "sensitive");
    assert_eq!(data["run_id"], made.1.public_id);
    // No row of the report, no mark, no path is in the answer.
    for secret in [
        "Dewi Lestari",
        "tenants/",
        "watermark",
        &rows().await[0].watermark.clone().unwrap(),
    ] {
        assert!(!asked.text().contains(secret), "{secret}");
    }
    let item = format!("{address}/{id}");

    // Not yet.
    let early = api::get(&app, ASKER, &format!("{item}/file")).await;
    early.assert_status(403);
    // Not by the asker.
    let own = api::put(&app, ASKER, &item, "own-1", json!({ "decision": "approve" })).await;
    own.assert_status(403);
    // Not by one who may export and is not trusted with it.
    api::put(&app, EXPORTER, &item, "exp-1", json!({ "decision": "approve" }))
        .await
        .assert_status(403);
    // Not with words that are not a decision.
    api::put(&app, APPROVER, &item, "bad-1", json!({ "decision": "maybe" }))
        .await
        .assert_status(422);
    api::put(
        &app,
        APPROVER,
        &item,
        "bad-2",
        json!({ "decision": "approve", "tenant_id": 3 }),
    )
    .await
    .assert_status(422);
    let approved = api::put(&app, APPROVER, &item, "ok-1", json!({ "decision": "approve" })).await;
    approved.assert_ok();
    assert_eq!(api::body(&approved)["data"]["status"], "approved");
    api::put(&app, APPROVER, &item, "ok-2", json!({ "decision": "reject" }))
        .await
        .assert_status(409);

    // Another person finds nothing there, whoever they are.
    for sub in [APPROVER, KEEPER] {
        let stolen = api::get(&app, sub, &format!("{item}/file")).await;
        stolen.assert_status(404);
    }
    let file = api::get(&app, ASKER, &format!("{item}/file")).await;
    file.assert_ok();
    file.assert_header_contains("content-type", "text/csv");
    file.assert_header_contains("cache-control", "no-store");
    let text = file.text();
    assert!(text.contains("Rapat direksi") && text.contains("Dewi Lestari"));
    assert!(text.contains(&rows().await[0].watermark.clone().unwrap()));
    // And not again.
    let second = api::get(&app, ASKER, &format!("{item}/file")).await;
    second.assert_status(410);
    assert_eq!(api::body(&second)["error"]["code"], "export_spent");
    assert!(!second.text().contains("Dewi Lestari"));
    assert_eq!(rows().await[0].download_count, 1);
    let logged = trail().await;
    assert_eq!(logged.last().unwrap().1["reason"], "spent");

    // Without the right to analytics, nothing; without a token, nothing.
    api::post(&app, TRUSTED, &address, "ask-t", body.clone())
        .await
        .assert_status(403);
    app.post(format!("/api/v1/hrms{address}"))
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(401);
}

#[laravel::test(app = create)]
async fn api_takes_back_a_grant_and_refuses_what_is_not_asked_right(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let world = world(&app, &platform).await;
    drop(web);
    let _api = bearers_of(&CALLERS);
    staff().await;
    let made = ready(&world, ASKER, confidential()).await;
    let address = exports_of(&made);

    // A purpose is asked for, and a format is one of three.
    api::post(&app, ASKER, &address, "p-1", json!({ "format": "csv" }))
        .await
        .assert_status(422);
    api::post(
        &app,
        ASKER,
        &address,
        "p-2",
        json!({ "format": "docx", "purpose": "x" }),
    )
    .await
    .assert_status(422);
    api::post(
        &app,
        ASKER,
        &address,
        "p-3",
        json!({ "purpose": "x", "branch_ids": [1] }),
    )
    .await
    .assert_status(422);
    assert!(rows().await.is_empty());

    // Someone else's run, a run made up, and a report made up: not found.
    api::post(&app, EXPORTER, &address, "p-4", json!({ "purpose": "Rapat" }))
        .await
        .assert_status(404);
    api::post(
        &app,
        ASKER,
        &format!("/reports/{}/runs/no-such-run/exports", made.0.definition.public_id),
        "p-5",
        json!({ "purpose": "Rapat" }),
    )
    .await
    .assert_status(404);

    // People's rows, no approval asked: the grant is there, and the one who keeps the trail takes it back.
    let asked = api::post(
        &app,
        ASKER,
        &address,
        "p-6",
        json!({ "purpose": "Rapat", "format": "xlsx" }),
    )
    .await;
    asked.assert_status(201);
    let id = api::body(&asked)["data"]["id"].as_u64().unwrap();
    assert_eq!(api::body(&asked)["data"]["status"], "approved");
    assert_eq!(api::body(&asked)["data"]["format"], "xlsx");
    let item = format!("{address}/{id}");
    api::put(&app, EXPORTER, &item, "r-1", json!({ "decision": "revoke" }))
        .await
        .assert_status(403);
    let revoked = api::put(&app, KEEPER, &item, "r-2", json!({ "decision": "revoke" })).await;
    revoked.assert_ok();
    assert_eq!(api::body(&revoked)["data"]["status"], "revoked");
    api::put(&app, KEEPER, &item, "r-3", json!({ "decision": "revoke" }))
        .await
        .assert_status(409);
    let file = api::get(&app, ASKER, &format!("{item}/file")).await;
    file.assert_status(403);
    assert_eq!(api::body(&file)["error"]["code"], "export_revoked");
}

// The most rows an export may hold.

/// The run of `made`, said to hold `rows` rows, with a file that really holds them.
async fn holding(made: &(Report, Run), rows: usize) {
    let tenant = tenant_row().await;
    in_tenant("maju-jaya", async || {
        let mut lines = Vec::with_capacity(rows + 1);
        lines.push(vec!["number".to_owned(), "name".to_owned()]);
        lines.extend((0..rows).map(|_| vec!["E".to_owned(), "N".to_owned()]));
        let file = SealedOutputs.keep(&tenant, &csv_bytes(&lines).unwrap()).await.unwrap();
        update!(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::query()
            .filter(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::id.eq(made.1.id)) {
            row_count: Some(i32::try_from(rows).unwrap()),
            output_file: Some(file),
        })
        .await
        .unwrap();
    })
    .await;
}

async fn run_of(made: &(Report, Run)) -> Run {
    in_tenant("maju-jaya", async || {
        PostgresRunRepository
            .by_public_id(TenantScope::of(&tenant_row().await), &made.1.public_id)
            .await
            .unwrap()
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_file_of_the_limit_is_taken_in_every_format_and_one_row_more_is_refused(app: Application) {
    use crate::domains::analytics::{ROW_LIMIT, TOO_MANY_ROWS};

    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    hold(ASKER, &[permission::ANALYTICS_VIEW, permission::EMPLOYEES_VIEW]).await;
    let made = ready(&world, ASKER, internal()).await;

    // At the limit: asked for, and given, as a CSV, a sheet and a PDF.
    holding(&made, ROW_LIMIT).await;
    let fresh = run_of(&made).await;
    let made = (made.0, fresh);
    for format in [ExportFormat::Csv, ExportFormat::Xlsx, ExportFormat::Pdf] {
        let granted = ask(&world, ASKER, &made, None, format).await.unwrap();
        let taken = take(&world, ASKER, &made, granted.id).await.unwrap();
        assert!(!taken.bytes.is_empty(), "{format:?}");
    }

    // One more: refused when asked, and no grant is left behind.
    holding(&made, ROW_LIMIT + 1).await;
    let fresh = run_of(&made).await;
    let made = (made.0, fresh);
    let before = rows().await.len();
    for format in [ExportFormat::Csv, ExportFormat::Xlsx, ExportFormat::Pdf] {
        let refused = ask(&world, ASKER, &made, None, format).await.unwrap_err();
        assert_eq!(refused, ExportRefusal::TooManyRows);
        assert_eq!(refused.message(), TOO_MANY_ROWS);
    }
    assert_eq!(rows().await.len(), before);
}

#[laravel::test(app = create)]
async fn a_file_that_holds_more_than_its_run_says_is_refused_when_it_is_read(app: Application) {
    use crate::domains::analytics::ROW_LIMIT;

    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    staff().await;
    hold(ASKER, &[permission::ANALYTICS_VIEW, permission::EMPLOYEES_VIEW]).await;
    let made = ready(&world, ASKER, internal()).await;
    let granted = ask(&world, ASKER, &made, None, ExportFormat::Csv).await.unwrap();

    // The file grew past what the run says it holds; the grant is not used up by being refused.
    holding(&made, ROW_LIMIT + 1).await;
    in_tenant("maju-jaya", async || {
        update!(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::query()
            .filter(crate::domains::analytics::infrastructure::records::AnalyticsReportRun::id.eq(made.1.id)) {
            row_count: Some(2),
        })
        .await
        .unwrap();
    })
    .await;
    let fresh = run_of(&made).await;
    let made = (made.0, fresh);

    assert_eq!(
        take(&world, ASKER, &made, granted.id).await.err(),
        Some(ExportRefusal::TooManyRows)
    );
    let kept = rows().await;
    assert_eq!(kept[0].download_count, 0);
    let logged = trail().await;
    assert!(
        logged.iter().any(|(_, meta)| meta["reason"] == "too_many_rows"),
        "{logged:?}"
    );
    assert!(!actions(&logged).contains(&"analytics.report_export_downloaded"));
}
