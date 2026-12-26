//! Running a report: a preview now, a run by a job into a file, and the API that asks for one. The view
//! a run reads through is the asker's own, worked out when it reads; a client only narrows it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use laravel::http::client::{self, HttpFake, Request};
use laravel::model::{create, update};
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;
use sso_sas::testing::FakePlatform;

use super::audience_tests::{World, day, user, world};
use crate::domains::analytics::application::ports::{Feeds, Outputs, Ports};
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
use crate::domains::analytics::infrastructure::records::{AnalyticsReportDefinition, AnalyticsReportVersion};
use crate::domains::analytics::infrastructure::run_files::SealedOutputs;
use crate::domains::analytics::infrastructure::tenant_journal::TenantJournal;
use crate::domains::analytics::infrastructure::viewers::ReaderViewers;
use crate::domains::analytics::{
    AggregateFn, Aggregation, CertState, Certification, CertificationRepository as _, Classification, Direction, Feed,
    FeedQuery, NewReport, NewRun, Operand, Order, Period, Previewed, Report, ReportFilter, ReportRefusal,
    ReportRepository as _, ReportSpec, Row, Run, RunKind, RunParams, RunPeriod, RunRefusal, RunReport, RunReportJob,
    RunRepository as _, RunStatus, SaveReport, Settings, SettingsRepository as _, Table, Value, allowlist, between,
    catalog, check_filters, dataset, manage_reports, ports, read_dataset, run_reports, shape,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access;
use crate::shared::files::vault;
use crate::shared::tenancy::{Tenant, TenantScope, branch_access};
use crate::testing::fixtures::workforce::employee;
use crate::testing::fixtures::{api, create, in_tenant, platform, sso_tenant, tenant_id, token_of};

pub(super) fn spec(dataset: &str, fields: &[&str]) -> ReportSpec {
    ReportSpec {
        dataset: dataset.to_owned(),
        fields: fields.iter().map(|name| (*name).to_owned()).collect(),
        filters: Vec::new(),
        group_by: Vec::new(),
        aggregates: Vec::new(),
        order_by: Vec::new(),
        retain_days: None,
    }
}

pub(super) fn roster() -> ReportSpec {
    spec("employees.roster", &["number", "name", "branch_id"])
}

pub(super) fn december() -> RunParams {
    RunParams {
        period: Some(RunPeriod {
            from: day("2026-12-01"),
            to: day("2026-12-31"),
        }),
        filters: Vec::new(),
    }
}

fn narrowed_to(branch: u64) -> RunParams {
    RunParams {
        filters: vec![ReportFilter::Is {
            field: "branch_id".to_owned(),
            value: Operand::Int(branch as i64),
        }],
        ..december()
    }
}

pub(super) async fn saved(world: &World, sub: &str, spec: ReportSpec) -> Report {
    let actor = user(sub).await;
    in_tenant("maju-jaya", async || {
        let command = SaveReport {
            id: None,
            name: "Laporan uji".to_owned(),
            spec,
        };

        manage_reports::save(&ports(), &world.tenant, &actor, command)
            .await
            .unwrap()
            .unwrap()
    })
    .await
}

fn asking(report: &Report, params: RunParams) -> RunReport {
    RunReport {
        report_id: report.definition.public_id.clone(),
        version: None,
        params,
        purpose: None,
    }
}

async fn enqueue(world: &World, sub: &str, report: &Report, params: RunParams) -> Result<Run, RunRefusal> {
    let actor = user(sub).await;
    in_tenant("maju-jaya", async || {
        run_reports::enqueue(&ports(), &world.tenant, &actor, asking(report, params))
            .await
            .unwrap()
    })
    .await
}

async fn execute(world: &World, run: &crate::domains::analytics::Run, sub: &str) {
    in_tenant("maju-jaya", async || {
        run_reports::execute(&ports(), &world.tenant, &run.public_id, sub)
            .await
            .unwrap();
    })
    .await;
}

async fn row_of(run: &crate::domains::analytics::Run) -> crate::domains::analytics::Run {
    let tenant = tenant_row().await;
    in_tenant("maju-jaya", async || {
        ports()
            .runs()
            .by_public_id(TenantScope::of(&tenant), &run.public_id)
            .await
            .unwrap()
            .expect("the run row stays")
    })
    .await
}

async fn tenant_row() -> Tenant {
    crate::testing::fixtures::workforce::tenant().await
}

async fn audited() -> Vec<AuditEvent> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("analytics.report_run"))
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

/// The numbers of the people a table lists.
fn numbers(table: &Table) -> Vec<String> {
    let place = table
        .columns
        .iter()
        .position(|name| name == "number")
        .expect("a number column");
    let mut numbers: Vec<String> = table
        .rows
        .iter()
        .map(|row| match &row[place] {
            Value::Text(number) => number.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    numbers.sort();

    numbers
}

async fn file_of(run: &crate::domains::analytics::Run) -> String {
    let path = run.output_file.clone().expect("a file");

    String::from_utf8_lossy(&vault::get(&path).await.unwrap()).into_owned()
}

async fn previewed(world: &World, sub: &str, report: &Report, params: RunParams) -> Previewed {
    let actor = user(sub).await;
    in_tenant("maju-jaya", async || {
        run_reports::preview(&ports(), &world.tenant, &actor, asking(report, params))
            .await
            .unwrap()
            .unwrap()
    })
    .await
}

/// The ports with the two things a test must be able to break or to make up: where the rows come from
/// and where the file goes.
pub(super) struct Wired {
    certifications: PostgresCertificationRepository,
    settings: PostgresSettingsRepository,
    reports: PostgresReportRepository,
    runs: PostgresRunRepository,
    accounts: PlatformAccounts,
    journal: TenantJournal,
    holders: PermissionHolders,
    audiences: ReaderAudiences,
    feeds: Feeding,
    outputs: Keeping,
    grants: PostgresGrantRepository,
    team: BellTeam,
    trail: PostgresAuditReader,
    governance: PostgresGovernanceRepository,
    viewers: ReaderViewers,
    anomalies: PostgresAnomalyRepository,
}

/// Rows made up for some datasets, a failure for all, or the real ones.
#[derive(Default)]
pub(super) struct Feeding {
    pub(super) canned: Vec<(&'static str, Vec<Row>)>,
    pub(super) fails: Option<&'static str>,
    /// The datasets whose reading breaks, while the others are read as they are.
    pub(super) fails_on: Vec<&'static str>,
}

impl Feeds for Feeding {
    async fn rows(&self, scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
        if let Some(message) = self.fails {
            return Err(laravel::Error::msg(message));
        }
        if self.fails_on.contains(&dataset) {
            return Err(laravel::Error::msg("the source of this dataset is down"));
        }
        match self.canned.iter().find(|(name, _)| *name == dataset) {
            Some((_, rows)) => Ok(Feed {
                rows: rows.clone(),
                as_of: laravel::now().timestamp(),
            }),
            None => SourceFeeds.rows(scope, dataset, query).await,
        }
    }
}

#[derive(Default)]
pub(super) struct Keeping {
    fails: AtomicBool,
}

impl Outputs for Keeping {
    async fn keep(&self, tenant: &Tenant, contents: &[u8]) -> laravel::Result<String> {
        if self.fails.load(Ordering::SeqCst) {
            return Err(laravel::Error::msg("the disk is full of other tenants' files"));
        }

        SealedOutputs.keep(tenant, contents).await
    }

    async fn remove(&self, path: &str) -> laravel::Result<()> {
        SealedOutputs.remove(path).await
    }

    async fn read(&self, path: &str) -> laravel::Result<Vec<u8>> {
        SealedOutputs.read(path).await
    }
}

impl Ports for Wired {
    type Certifications = PostgresCertificationRepository;
    type Settings = PostgresSettingsRepository;
    type Definitions = PostgresReportRepository;
    type Runs = PostgresRunRepository;
    type Outputs = Keeping;
    type Accounts = PlatformAccounts;
    type Journal = TenantJournal;
    type Holders = PermissionHolders;
    type Audiences = ReaderAudiences;
    type Feeds = Feeding;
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

pub(super) fn wired(feeds: Feeding) -> Wired {
    Wired {
        certifications: PostgresCertificationRepository,
        settings: PostgresSettingsRepository,
        reports: PostgresReportRepository,
        runs: PostgresRunRepository,
        accounts: PlatformAccounts,
        journal: TenantJournal,
        holders: PermissionHolders,
        audiences: ReaderAudiences,
        feeds,
        outputs: Keeping::default(),
        grants: PostgresGrantRepository,
        team: BellTeam,
        trail: PostgresAuditReader,
        governance: PostgresGovernanceRepository,
        viewers: ReaderViewers,
        anomalies: PostgresAnomalyRepository,
    }
}

/// Certifies every metric made of the dataset, at the version in force.
async fn certify(tenant: &Tenant, dataset: &str) {
    let scope = TenantScope::of(tenant);
    in_tenant("maju-jaya", async || {
        for metric in catalog().iter().filter(|metric| metric.dataset == dataset) {
            let row = Certification {
                key: metric.key,
                version: metric.version,
                state: CertState::Certified,
                owner_sub: Some("sub-budi".to_owned()),
                certified_by_sub: Some("sub-sari".to_owned()),
                certified_at: Some(laravel::now().timestamp()),
                validation_note: "dicocokkan".to_owned(),
            };
            ports().certifications().save(scope, &row).await.unwrap();
        }
    })
    .await;
}

// The shape of what a report makes, and what a run is allowed to become.

#[test]
fn a_run_only_moves_forward() {
    use RunStatus::*;
    assert!(Queued.can_become(Running) && Queued.can_become(Failed) && Queued.can_become(Cancelled));
    assert!(Running.can_become(Succeeded) && Running.can_become(Failed));
    assert!(Succeeded.can_become(Expired));
    for (from, to) in [
        (Running, Queued),
        (Succeeded, Running),
        (Succeeded, Failed),
        (Failed, Succeeded),
        (Failed, Running),
        (Expired, Succeeded),
        (Expired, Queued),
        (Cancelled, Running),
        (Queued, Succeeded),
        (Queued, Expired),
        (Running, Expired),
    ] {
        assert!(!from.can_become(to), "{from:?} became {to:?}");
    }
    for status in [Queued, Running, Succeeded, Failed, Expired, Cancelled] {
        assert_eq!(RunStatus::parse(status.as_str()), Some(status));
    }
    assert_eq!(RunKind::parse("preview"), Some(RunKind::Preview));
    assert_eq!(RunKind::parse("export"), None);
}

#[test]
fn a_period_runs_forward_and_not_for_more_than_a_year() {
    let period = |from: &str, to: &str| RunPeriod {
        from: day(from),
        to: day(to),
    };
    assert!(period("2026-12-01", "2026-12-31").check().is_ok());
    assert!(period("2026-12-01", "2026-12-01").check().is_ok());
    assert!(period("2025-12-31", "2026-12-31").check().is_ok());
    assert_eq!(period("2026-12-31", "2026-12-01").check(), Err(RunRefusal::BadPeriod));
    assert_eq!(period("2025-01-01", "2026-12-31").check(), Err(RunRefusal::BadPeriod));
    // Nothing but the days can be said in it.
    assert!(
        serde_json::from_value::<RunParams>(
            json!({ "period": { "from": "2026-12-01", "to": "2026-12-02", "branch_ids": [1] } })
        )
        .is_err()
    );
    assert!(serde_json::from_value::<RunParams>(json!({ "tenant_id": 3 })).is_err());
    assert!(serde_json::from_value::<RunParams>(json!({})).is_ok());
}

fn person(id: i64, department: &str, gross: i64) -> Row {
    Row::new([
        ("employee_id", Value::Int(id)),
        ("department", Value::Text(department.to_owned())),
        ("gross", Value::Money(gross)),
    ])
}

fn summary(order_by: Vec<Order>) -> ReportSpec {
    ReportSpec {
        group_by: vec!["department".to_owned()],
        aggregates: vec![
            Aggregation {
                function: AggregateFn::Count,
                field: None,
            },
            Aggregation {
                function: AggregateFn::Sum,
                field: Some("gross".to_owned()),
            },
            Aggregation {
                function: AggregateFn::Avg,
                field: Some("gross".to_owned()),
            },
            Aggregation {
                function: AggregateFn::Min,
                field: Some("gross".to_owned()),
            },
            Aggregation {
                function: AggregateFn::Max,
                field: Some("gross".to_owned()),
            },
        ],
        order_by,
        ..spec("payroll.person_figures", &[])
    }
}

fn people() -> Vec<Row> {
    vec![
        person(1, "A", 100),
        person(2, "A", 200),
        person(3, "A", 300),
        person(4, "B", 50),
        person(5, "B", 50),
        person(6, "B", 50),
        person(7, "B", 51),
    ]
}

#[test]
fn a_summary_groups_aggregates_and_orders() {
    let table = shape(&summary(Vec::new()), &people(), 3);
    assert_eq!(
        table.columns,
        [
            "department",
            "count",
            "sum_gross",
            "avg_gross",
            "min_gross",
            "max_gross"
        ]
    );
    // Groups come out in the order of what they are grouped by.
    assert_eq!(
        table.rows,
        vec![
            vec![
                Value::Text("A".into()),
                Value::Int(3),
                Value::Money(600),
                Value::Money(200),
                Value::Money(100),
                Value::Money(300)
            ],
            vec![
                Value::Text("B".into()),
                Value::Int(4),
                Value::Money(201),
                // 50.25, to the nearest whole rupiah.
                Value::Money(50),
                Value::Money(50),
                Value::Money(51)
            ],
        ]
    );

    let backwards = shape(
        &summary(vec![Order {
            field: "sum_gross".to_owned(),
            direction: Direction::Asc,
        }]),
        &people(),
        3,
    );
    assert_eq!(backwards.rows[0][0], Value::Text("B".into()));
    let descending = shape(
        &summary(vec![Order {
            field: "sum_gross".to_owned(),
            direction: Direction::Desc,
        }]),
        &people(),
        3,
    );
    assert_eq!(descending.rows[0][0], Value::Text("A".into()));
}

#[test]
fn a_group_of_few_people_has_its_figures_hidden() {
    // Three people are fewer than four: what they were paid would tell who earns what.
    let table = shape(&summary(Vec::new()), &people(), 4);
    assert_eq!(table.rows[0][0], Value::Text("A".into()));
    assert!(
        table.rows[0][1..].iter().all(|cell| *cell == Value::Text("<4".into())),
        "{:?}",
        table.rows[0]
    );
    assert_eq!(table.rows[1][1], Value::Int(4));

    // A table of what is not people has no such group.
    let tickets = vec![Row::new([
        ("department", Value::Text("A".into())),
        ("gross", Value::Money(5)),
    ])];
    let table = shape(&summary(Vec::new()), &tickets, 4);
    assert_eq!(table.rows[0][1], Value::Int(1));

    // Nothing at all still has its one row of totals.
    let none = shape(
        &ReportSpec {
            aggregates: vec![Aggregation {
                function: AggregateFn::Count,
                field: None,
            }],
            ..spec("employees.roster", &[])
        },
        &[],
        4,
    );
    assert_eq!(none.rows, vec![vec![Value::Int(0)]]);
}

#[test]
fn a_detail_report_lists_its_fields_in_order() {
    let rows = vec![
        Row::new([
            ("number", Value::Text("E-2".into())),
            ("name", Value::Text("Eko".into())),
            ("age", Value::Null),
        ]),
        Row::new([
            ("number", Value::Text("E-1".into())),
            ("name", Value::Text("Dewi".into())),
            ("age", Value::Int(30)),
        ]),
    ];
    let listed = ReportSpec {
        order_by: vec![Order {
            field: "number".to_owned(),
            direction: Direction::Asc,
        }],
        ..spec("employees.roster", &["number", "age"])
    };
    let table = shape(&listed, &rows, 5);
    assert_eq!(table.columns, ["number", "age"]);
    assert_eq!(
        table.rows,
        vec![
            vec![Value::Text("E-1".into()), Value::Int(30)],
            vec![Value::Text("E-2".into()), Value::Null],
        ]
    );
}

#[test]
fn between_narrows_what_the_feed_could_not() {
    let joined = |text: &str| Row::new([("joined_on", Value::Date(day(text)))]);
    let rows = vec![
        joined("2023-01-02"),
        joined("2023-12-31"),
        joined("2024-01-01"),
        Row::new([("joined_on", Value::Null)]),
    ];
    let filter = ReportFilter::Between {
        field: "joined_on".to_owned(),
        from: Operand::Date(day("2023-01-01")),
        to: Operand::Date(day("2023-12-31")),
    };

    assert_eq!(between(&[filter], rows.clone()).len(), 2);
    // Without one, nothing is taken away.
    assert_eq!(between(&[], rows).len(), 4);
}

#[test]
fn a_clients_filter_is_for_fields_the_report_may_name_and_shows_no_more_than_it() {
    let list = allowlist("employees.roster").unwrap();
    let is = |field: &str, value: Operand| ReportFilter::Is {
        field: field.to_owned(),
        value,
    };

    assert!(
        check_filters(
            &[is("department", Operand::Text("Operasional".into()))],
            &list,
            Classification::Internal
        )
        .is_ok()
    );
    // Gender is about a person: a report that shows nothing of the kind cannot be asked about it.
    assert_eq!(
        check_filters(
            &[is("gender", Operand::Text("female".into()))],
            &list,
            Classification::Internal
        ),
        Err(ReportRefusal::BadFilter("gender".to_owned()))
    );
    assert!(
        check_filters(
            &[is("gender", Operand::Text("female".into()))],
            &list,
            Classification::Confidential
        )
        .is_ok()
    );
    for field in ["tenant_id", "branch_ids", "employee_id"] {
        assert_eq!(
            check_filters(&[is(field, Operand::Int(1))], &list, Classification::Sensitive),
            Err(ReportRefusal::UnknownField(field.to_owned()))
        );
    }
    assert_eq!(
        check_filters(&[is("department", Operand::Int(1))], &list, Classification::Sensitive),
        Err(ReportRefusal::BadFilter("department".to_owned()))
    );
}

// A preview.

#[laravel::test(app = create)]
async fn preview_is_synchronous_limited_to_50_rows_and_has_no_file(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    for n in 0..55 {
        employee(&format!("X-{n:03}"), "Orang Tambahan", "2024-01-02", None).await;
    }
    let report = saved(&world, "sub-sari", spec("employees.roster", &["number", "name"])).await;

    let shown = previewed(&world, "sub-sari", &report, december()).await;

    assert_eq!(shown.table.rows.len(), 50);
    assert_eq!(shown.total, 63);
    let run = row_of(&shown.run).await;
    assert_eq!(run.kind, RunKind::Preview);
    assert_eq!(run.status, RunStatus::Succeeded);
    assert_eq!(run.row_count, Some(63));
    assert!(run.output_file.is_none() && run.output_expires_at.is_none());
    assert_eq!(run.requested_by_sub, "sub-sari");
    assert_eq!(run.report_version, 1);
    assert_eq!(run.dataset, "employees.roster");
    // It is in the trail like any other run.
    let trail = audited().await;
    assert_eq!(trail.len(), 1);
    assert_eq!(trail[0].meta.0["kind"], "preview");
    assert_eq!(trail[0].meta.0["rows"], 63);
}

// A queued run, and the job that does it.

#[laravel::test(app = create)]
async fn run_enqueues_a_job_with_tenant_correlation_actor_and_run_key(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let queued = queue::fake();

    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();

    // Written down and waiting: nothing was read, and nothing of a view was kept.
    assert_eq!(run.status, RunStatus::Queued);
    assert_eq!(run.kind, RunKind::Run);
    assert!(run.effective_scope.is_none() && run.row_count.is_none() && run.lineage.is_none());
    assert!(audited().await.is_empty());
    let carried: Arc<Mutex<Option<RunReportJob>>> = Arc::default();
    let seen = carried.clone();
    queued.assert_pushed_where::<RunReportJob>(move |job| {
        *seen.lock().unwrap() = Some((**job).clone());
        true
    });
    let job = carried.lock().unwrap().clone().expect("the job");
    assert_eq!(job.tenant_public_id, tenant_id("maju-jaya"));
    assert_eq!(job.requested_by_sub, "sub-sari");
    assert_eq!(job.run_id, run.public_id);
    assert_eq!(job.idempotency_key, format!("run:{}", run.public_id));
    assert_eq!(Some(job.correlation_id.as_str()), run.correlation_id.as_deref());
    // There is no place in a job to say who may see what.
    let text = serde_json::to_string(&job).unwrap();
    assert!(
        !text.contains("branch") && !text.contains("audience") && !text.contains("scope"),
        "{text}"
    );
}

#[laravel::test(app = create)]
async fn job_run_twice_makes_one_output(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();

    execute(&world, &run, "sub-sari").await;
    let first = row_of(&run).await;
    execute(&world, &run, "sub-sari").await;
    let second = row_of(&run).await;

    assert_eq!(first.status, RunStatus::Succeeded);
    assert_eq!(first.row_count, Some(8));
    assert!(first.output_file.is_some());
    // The second try found nothing to do: the same file, the same finish, one line in the trail.
    assert_eq!(second, first);
    assert_eq!(audited().await.len(), 1);
    let csv = file_of(&second).await;
    assert!(csv.contains("number,name,branch_id"), "{csv}");
    assert!(csv.contains("Dewi Lestari"), "{csv}");
    assert_eq!(csv.lines().count(), 9);
}

#[laravel::test(app = create)]
async fn a_file_that_would_start_a_formula_is_made_safe(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    employee("E-99", "=HYPERLINK(\"http://x\")", "2024-01-02", None).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();

    execute(&world, &run, "sub-sari").await;

    let csv = file_of(&row_of(&run).await).await;
    assert!(csv.contains("'=HYPERLINK"), "{csv}");
    assert!(!csv.contains(",=HYPERLINK"), "{csv}");
}

// Whose view it reads through.

#[laravel::test(app = create)]
async fn client_filter_cannot_widen_scope(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-cabang", roster()).await;

    // Asked for in the page: Barat's holder names Timur and gets no one, and the record says Barat.
    let shown = previewed(&world, "sub-cabang", &report, narrowed_to(world.timur)).await;
    assert_eq!(shown.total, 0);
    let scope = shown.run.effective_scope.clone().expect("the view that was read");
    assert_eq!(scope["audience"], "branches");
    assert_eq!(scope["branches"], json!([world.barat]));
    assert_eq!(scope["people"], 2);

    // The same in the job.
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-cabang", &report, narrowed_to(world.timur))
        .await
        .unwrap();
    execute(&world, &run, "sub-cabang").await;
    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Succeeded);
    assert_eq!(done.row_count, Some(0));
    assert_eq!(done.effective_scope.as_ref().unwrap()["branches"], json!([world.barat]));
    assert!(!file_of(&done).await.contains("E-3"));

    // And naming both branches gives Barat's own and no more.
    let both = RunParams {
        filters: vec![ReportFilter::In {
            field: "branch_id".to_owned(),
            values: vec![Operand::Int(world.timur as i64), Operand::Int(world.barat as i64)],
        }],
        ..december()
    };
    let shown = previewed(&world, "sub-cabang", &report, both).await;
    assert_eq!(numbers(&shown.table), ["E-1", "E-2"]);
    // Without a filter the company's view is the company's.
    let all = previewed(
        &world,
        "sub-sari",
        &saved(&world, "sub-sari", roster()).await,
        december(),
    )
    .await;
    assert_eq!(all.total, 8);
    assert_eq!(all.run.effective_scope.unwrap()["audience"], "company");
}

#[laravel::test(app = create)]
async fn job_rederives_audience_at_run_time(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-cabang", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-cabang", &report, december()).await.unwrap();

    // The permission is taken away between the queue and the job.
    let holder = user("sub-cabang").await;
    in_tenant("maju-jaya", async || {
        access::sync_access(&holder, &world.tenant, &[], &[]).await.unwrap();
    })
    .await;
    execute(&world, &run, "sub-cabang").await;

    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Failed);
    assert_eq!(done.error.as_deref(), Some(RunRefusal::NotAllowed.message().as_str()));
    assert!(done.output_file.is_none() && done.row_count.is_none());
    let trail = audited().await;
    assert_eq!(trail.len(), 1);
    assert_eq!(trail[0].meta.0["status"], "failed");
    assert_eq!(trail[0].meta.0["rows"], 0);
}

#[laravel::test(app = create)]
async fn job_reads_through_the_view_it_finds_when_it_runs(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-timur", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-timur", &report, december()).await.unwrap();

    // Asked by the one who sees Timur; by the time it runs, the grant has moved to Barat.
    let holder = user("sub-timur").await;
    in_tenant("maju-jaya", async || {
        branch_access::save(TenantScope::of(&world.tenant), holder.id, &[world.barat])
            .await
            .unwrap();
    })
    .await;
    execute(&world, &run, "sub-timur").await;

    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Succeeded);
    assert_eq!(done.row_count, Some(2));
    assert_eq!(done.effective_scope.as_ref().unwrap()["audience"], "branches");
    assert_eq!(done.effective_scope.as_ref().unwrap()["branches"], json!([world.barat]));
    let file = file_of(&done).await;
    assert!(file.contains("E-1") && !file.contains("E-3"), "{file}");
}

#[laravel::test(app = create)]
async fn a_report_that_stopped_being_theirs_is_not_run_by_the_job(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let visibility = async |kind: &str| {
        in_tenant("maju-jaya", async || {
            update!(AnalyticsReportDefinition::query().filter(AnalyticsReportDefinition::id.eq(report.definition.id)) {
                visibility: kind.to_owned(),
            })
            .await
            .unwrap();
        })
        .await;
    };

    // Shared, so another person may ask for it; withdrawn before the job comes.
    visibility("shared").await;
    let run = enqueue(&world, "sub-timur", &report, december()).await.unwrap();
    visibility("private").await;
    execute(&world, &run, "sub-timur").await;

    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Failed);
    assert_eq!(done.error.as_deref(), Some(RunRefusal::NotAllowed.message().as_str()));
    assert!(done.output_file.is_none() && done.row_count.is_none());
}

// What may be run.

#[laravel::test(app = create)]
async fn uncertified_payroll_class_report_is_refused(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", spec("payroll.period_figures", &["period", "gross"])).await;
    let _queued = queue::fake();

    // Money is not put in a report before the figures made of it are certified.
    assert_eq!(
        enqueue(&world, "sub-sari", &report, december()).await.unwrap_err(),
        RunRefusal::NotCertified
    );
    let actor = user("sub-sari").await;
    let refused = in_tenant("maju-jaya", async || {
        run_reports::preview(&ports(), &world.tenant, &actor, asking(&report, december()))
            .await
            .unwrap()
    })
    .await;
    assert_eq!(refused.unwrap_err(), RunRefusal::NotCertified);

    certify(&world.tenant, "payroll.period_figures").await;
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    execute(&world, &run, "sub-sari").await;
    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Succeeded);
    assert_eq!(done.certification.as_deref(), Some("certified"));

    // A certification taken back before the job runs is taken back for the job too.
    let again = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    let scope = TenantScope::of(&world.tenant);
    in_tenant("maju-jaya", async || {
        for metric in catalog()
            .iter()
            .filter(|metric| metric.dataset == "payroll.period_figures")
        {
            let mut row = ports().certifications().find(scope, metric.key).await.unwrap().unwrap();
            row.state = CertState::Draft;
            ports().certifications().save(scope, &row).await.unwrap();
        }
    })
    .await;
    execute(&world, &again, "sub-sari").await;
    let failed = row_of(&again).await;
    assert_eq!(failed.status, RunStatus::Failed);
    assert_eq!(
        failed.error.as_deref(),
        Some(RunRefusal::NotCertified.message().as_str())
    );
    assert!(failed.output_file.is_none());
}

#[laravel::test(app = create)]
async fn operational_report_is_labelled_uncertified(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;

    let shown = previewed(&world, "sub-sari", &report, december()).await;
    assert_eq!(shown.run.certification.as_deref(), Some("uncertified"));
    assert_eq!(shown.run.lineage.as_ref().unwrap()["certification"], "uncertified");

    certify(&world.tenant, "employees.roster").await;
    let shown = previewed(&world, "sub-sari", &report, december()).await;
    assert_eq!(shown.run.certification.as_deref(), Some("certified"));
}

#[laravel::test(app = create)]
async fn the_saved_version_is_checked_again_when_it_runs(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();

    // A row that was changed behind the use cases' back, to a field nobody may name.
    in_tenant("maju-jaya", async || {
        update!(AnalyticsReportVersion::query().filter(AnalyticsReportVersion::definition_id.eq(report.definition.id)) {
            fields: laravel::db::Json(vec!["number".to_owned(), "nik".to_owned()]),
        })
        .await
        .unwrap();
    })
    .await;
    execute(&world, &run, "sub-sari").await;

    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Failed);
    assert!(done.error.unwrap().starts_with("Susunan laporan tidak lagi sah."));
    assert!(done.output_file.is_none());
    // And it is not taken at the door either.
    assert!(matches!(
        enqueue(&world, "sub-sari", &report, december()).await.unwrap_err(),
        RunRefusal::Report(ReportRefusal::UnknownField(_))
    ));
}

#[laravel::test(app = create)]
async fn filters_of_the_report_and_between_apply_in_a_run(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let mut hired = spec("employees.roster", &["number", "joined_on"]);
    hired.filters = vec![ReportFilter::Between {
        field: "joined_on".to_owned(),
        from: Operand::Date(day("2023-01-01")),
        to: Operand::Date(day("2024-01-31")),
    }];
    let report = saved(&world, "sub-sari", hired).await;

    let shown = previewed(&world, "sub-sari", &report, december()).await;
    // E-1 (2023-01-02), E-2 (2023-06-01), E-6, E-7 and E-8 (2024-01-02).
    assert_eq!(numbers(&shown.table), ["E-1", "E-2", "E-6", "E-7", "E-8"]);

    // The client's range narrows it more, and cannot undo the report's own.
    let wider = RunParams {
        filters: vec![ReportFilter::Between {
            field: "joined_on".to_owned(),
            from: Operand::Date(day("2020-01-01")),
            to: Operand::Date(day("2023-12-31")),
        }],
        ..december()
    };
    assert_eq!(
        numbers(&previewed(&world, "sub-sari", &report, wider).await.table),
        ["E-1", "E-2"]
    );
}

#[laravel::test(app = create)]
async fn a_small_group_in_a_summary_is_hidden(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let counted = ReportSpec {
        group_by: vec!["department".to_owned()],
        aggregates: vec![Aggregation {
            function: AggregateFn::Count,
            field: None,
        }],
        ..spec("employees.roster", &[])
    };
    let report = saved(&world, "sub-sari", counted).await;

    let shown = previewed(&world, "sub-sari", &report, december()).await;

    let by_department = |name: &str| {
        shown
            .table
            .rows
            .iter()
            .find(|row| row[0] == Value::Text(name.to_owned()))
            .map(|row| row[1].clone())
    };
    // Three people in Operasional are fewer than the five a tenant hides by default.
    assert_eq!(by_department("Operasional"), Some(Value::Text("<5".to_owned())));
    assert!(
        matches!(by_department("Keuangan"), Some(Value::Int(count)) if count >= 5),
        "{:?}",
        shown.table.rows
    );
}

// What a run keeps, and for how long.

#[laravel::test(app = create)]
async fn lineage_records_dataset_metric_versions_as_of_and_payroll_snapshot(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    certify(&world.tenant, "payroll.period_figures").await;
    let report = saved(&world, "sub-sari", spec("payroll.period_figures", &["period", "gross"])).await;
    let period = Row::new([
        ("period", Value::Text("2026-11".into())),
        ("starts_on", Value::Date(day("2026-11-01"))),
        ("ends_on", Value::Date(day("2026-11-30"))),
        ("state", Value::Text("locked".into())),
        ("version", Value::Int(3)),
        ("snapshot_id", Value::Int(77)),
        ("rule_version", Value::Text("r1".into())),
        ("employees", Value::Int(8)),
        ("gross", Value::Money(80_000_000)),
        ("net", Value::Money(70_000_000)),
        ("overtime", Value::Money(1_000_000)),
    ]);
    let ports = wired(Feeding {
        canned: vec![("payroll.period_figures", vec![period])],
        ..Feeding::default()
    });
    let actor = user("sub-sari").await;
    let _queued = queue::fake();

    let run = in_tenant("maju-jaya", async || {
        let run = run_reports::enqueue(&ports, &world.tenant, &actor, asking(&report, december()))
            .await
            .unwrap()
            .unwrap();
        run_reports::execute(&ports, &world.tenant, &run.public_id, "sub-sari")
            .await
            .unwrap();

        run
    })
    .await;

    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Succeeded);
    let lineage = done.lineage.clone().expect("a lineage");
    assert_eq!(lineage["dataset"], "payroll.period_figures");
    assert_eq!(lineage["report_version"], 1);
    assert_eq!(lineage["as_of"], "2026-12-14T03:00:00Z");
    assert_eq!(done.as_of, Some("2026-12-14T03:00:00Z".parse::<Timestamp>().unwrap()));
    assert_eq!(lineage["period"], json!({ "from": "2026-12-01", "to": "2026-12-31" }));
    assert_eq!(
        lineage["snapshots"],
        json!([{ "snapshot_id": 77, "period_version": 3 }])
    );
    assert_eq!(lineage["certification"], "certified");
    let versions = lineage["metric_versions"].as_array().unwrap();
    let on_dataset: Vec<_> = catalog()
        .iter()
        .filter(|metric| metric.dataset == "payroll.period_figures")
        .collect();
    assert_eq!(versions.len(), on_dataset.len());
    for metric in on_dataset {
        assert!(versions.contains(&json!({ "metric": metric.key.as_str(), "version": metric.version })));
    }
    let csv = file_of(&done).await;
    assert!(csv.contains("2026-11,80000000"), "{csv}");
}

#[laravel::test(app = create)]
async fn output_expires_and_purge_removes_file_but_keeps_run_row(app: Application) {
    let disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    execute(&world, &run, "sub-sari").await;
    let done = row_of(&run).await;
    let path = done.output_file.clone().unwrap();
    // Seven days from the day it ran, which is what the tenant has when it chose nothing.
    assert_eq!(
        done.output_expires_at,
        Some("2026-12-21T03:00:00Z".parse::<Timestamp>().unwrap())
    );

    let purge = || async {
        in_tenant("maju-jaya", async || {
            run_reports::purge_outputs(&ports(), &world.tenant).await.unwrap()
        })
        .await
    };
    // Not yet.
    app.travel_to("2026-12-20T03:00:00Z".parse::<Timestamp>().unwrap());
    assert_eq!(purge().await, 0);
    disk.assert_exists(&path).await;
    assert_eq!(row_of(&run).await.status, RunStatus::Succeeded);

    app.travel_to("2026-12-22T03:00:00Z".parse::<Timestamp>().unwrap());
    assert_eq!(purge().await, 1);
    disk.assert_missing(&path).await;
    let gone = row_of(&run).await;
    assert_eq!(gone.status, RunStatus::Expired);
    assert!(gone.output_file.is_none());
    // The row says what it said, and so does the trail.
    assert_eq!(gone.row_count, done.row_count);
    assert_eq!(gone.lineage, done.lineage);
    assert_eq!(gone.effective_scope, done.effective_scope);
    assert_eq!(audited().await.len(), 1);
    // Again, and nothing is left to do.
    assert_eq!(purge().await, 0);
}

#[laravel::test(app = create)]
async fn the_shorter_of_the_reports_days_and_the_tenants_is_kept(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let _queued = queue::fake();
    let scope = TenantScope::of(&world.tenant);
    let run_with = |own: Option<u8>| {
        let world = &world;
        async move {
            let mut kept = roster();
            kept.retain_days = own;
            let report = saved(world, "sub-sari", kept).await;
            let run = enqueue(world, "sub-sari", &report, december()).await.unwrap();
            execute(world, &run, "sub-sari").await;

            row_of(&run).await.output_expires_at.unwrap()
        }
    };
    let at = |text: &str| text.parse::<Timestamp>().unwrap();

    // The report asks for two days, the tenant has seven.
    assert_eq!(run_with(Some(2)).await, at("2026-12-16T03:00:00Z"));
    // The report asks for ten, the tenant has seven.
    assert_eq!(run_with(Some(10)).await, at("2026-12-21T03:00:00Z"));
    // The tenant chose three.
    in_tenant("maju-jaya", async || {
        let chosen = Settings {
            output_retention_days: 3,
            ..Settings::default()
        };
        ports().settings().save(scope, &chosen).await.unwrap();
    })
    .await;
    assert_eq!(run_with(Some(10)).await, at("2026-12-17T03:00:00Z"));
    assert_eq!(run_with(None).await, at("2026-12-17T03:00:00Z"));
}

#[laravel::test(app = create)]
async fn every_run_writes_audit_with_run_id(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let mut named = roster();
    named.filters = vec![ReportFilter::Is {
        field: "name".to_owned(),
        value: Operand::Text("Dewi Lestari".to_owned()),
    }];
    let report = saved(&world, "sub-sari", named).await;
    let _queued = queue::fake();

    let shown = previewed(&world, "sub-sari", &report, december()).await;
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    execute(&world, &run, "sub-sari").await;

    let trail = audited().await;
    assert_eq!(trail.len(), 2);
    let id = report.definition.public_id.clone();
    assert_eq!(
        trail[0].meta.0,
        json!({ "run_id": shown.run.public_id, "report": id, "version": 1, "dataset": "employees.roster",
                "kind": "preview", "status": "succeeded", "rows": 1 })
    );
    assert_eq!(
        trail[1].meta.0,
        json!({ "run_id": run.public_id, "report": id, "version": 1, "dataset": "employees.roster",
                "kind": "run", "status": "succeeded", "rows": 1 })
    );
    assert_eq!(trail[1].actor_sub.as_deref(), Some("sub-sari"));
    assert_eq!(
        trail[1].subject.as_deref(),
        Some(format!("analytics_run:{}", run.public_id).as_str())
    );
    // No value, no filter, no name.
    for line in &trail {
        let text = line.meta.0.to_string();
        assert!(
            !text.contains("Dewi") && !text.contains("Lestari") && !text.contains("E-1"),
            "{text}"
        );
    }
}

// What is said when it goes wrong, and who may look.

#[laravel::test(app = create)]
async fn error_path_isolation(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let actor = user("sub-sari").await;
    let leak = "relation hrms.employees of tenant sentosa row S-1 payroll.person_figures";
    let broken = wired(Feeding {
        fails: Some(leak),
        ..Feeding::default()
    });

    let run = in_tenant("maju-jaya", async || {
        let run = run_reports::enqueue(&broken, &world.tenant, &actor, asking(&report, december()))
            .await
            .unwrap()
            .unwrap();
        run_reports::execute(&broken, &world.tenant, &run.public_id, "sub-sari")
            .await
            .unwrap();

        run
    })
    .await;

    let done = row_of(&run).await;
    assert_eq!(done.status, RunStatus::Failed);
    let said = done.error.clone().unwrap();
    assert_eq!(said, RunRefusal::Broken.message());
    for word in ["sentosa", "S-1", "payroll", "hrms.", "relation"] {
        assert!(!said.contains(word), "{said}");
    }
    assert!(done.output_file.is_none());
    for line in audited().await {
        assert!(!line.meta.0.to_string().contains("sentosa"));
    }

    // A file that cannot be kept is the same: a fixed sentence, no run left running.
    let full = wired(Feeding::default());
    full.outputs.fails.store(true, Ordering::SeqCst);
    let again = in_tenant("maju-jaya", async || {
        let run = run_reports::enqueue(&full, &world.tenant, &actor, asking(&report, december()))
            .await
            .unwrap()
            .unwrap();
        run_reports::execute(&full, &world.tenant, &run.public_id, "sub-sari")
            .await
            .unwrap();

        run
    })
    .await;
    let done = row_of(&again).await;
    assert_eq!(done.status, RunStatus::Failed);
    assert_eq!(done.error.as_deref(), Some(RunRefusal::Broken.message().as_str()));
}

#[laravel::test(app = create)]
async fn a_floor_the_view_cannot_reach_fails_without_naming_the_dataset(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(
        &world,
        "sub-cabang",
        spec("payroll.period_figures", &["period", "gross"]),
    )
    .await;
    certify(&world.tenant, "payroll.period_figures").await;
    let _queued = queue::fake();

    // Turned away at the door, in words that say nothing of the data.
    let refused = enqueue(&world, "sub-cabang", &report, december()).await.unwrap_err();
    assert_eq!(refused, RunRefusal::BeyondScope);
    assert!(!refused.message().contains("payroll"));
}

#[laravel::test(app = create)]
async fn run_of_another_tenant_or_user_is_404(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    let show = |sub: &'static str, report_id: String, run_id: String| {
        let world = &world;
        async move {
            let actor = user(sub).await;
            in_tenant("maju-jaya", async || {
                run_reports::show(&ports(), &world.tenant, &actor, &report_id, &run_id)
                    .await
                    .unwrap()
            })
            .await
        }
    };
    let (report_id, run_id) = (report.definition.public_id.clone(), run.public_id.clone());

    assert_eq!(
        show("sub-sari", report_id.clone(), run_id.clone())
            .await
            .unwrap()
            .public_id,
        run_id
    );
    // Someone else, even one who sees the whole company.
    assert_eq!(
        show("sub-dewi", report_id.clone(), run_id.clone()).await,
        Err(RunRefusal::NotFound)
    );
    assert_eq!(
        show("sub-cabang", report_id.clone(), run_id.clone()).await,
        Err(RunRefusal::NotFound)
    );
    // Not by another report's address, nor by a made-up one.
    let other = saved(&world, "sub-sari", roster()).await;
    assert_eq!(
        show("sub-sari", other.definition.public_id, run_id.clone()).await,
        Err(RunRefusal::NotFound)
    );
    assert_eq!(
        show("sub-sari", report_id.clone(), "no-such-run".to_owned()).await,
        Err(RunRefusal::NotFound)
    );
    // A private report of someone else is not there to run.
    assert_eq!(
        enqueue(&world, "sub-cabang", &report, december()).await.unwrap_err(),
        RunRefusal::NotFound
    );

    // Another tenant has a run, and a report, whose public ids are not found here.
    let sentosa = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
        .await
        .unwrap();
    let sentosa = match sentosa {
        Some(tenant) => tenant,
        None => create!(Tenant {
            sso_tenant_id: tenant_id("sentosa"),
            name: "sentosa",
        })
        .await
        .unwrap(),
    };
    let (foreign_report, foreign_run) = in_tenant("sentosa", async || {
        let scope = TenantScope::of(&sentosa);
        let made = PostgresReportRepository
            .create(
                scope,
                NewReport {
                    name: "Laporan Sentosa".to_owned(),
                    owner_sub: "sub-sari".to_owned(),
                    spec: roster(),
                },
            )
            .await
            .unwrap();
        let run = PostgresRunRepository
            .create(
                scope,
                NewRun {
                    definition_id: made.definition.id,
                    report_version: 1,
                    dataset: "employees.roster".to_owned(),
                    kind: RunKind::Run,
                    requested_by_sub: "sub-sari".to_owned(),
                    params: december(),
                    purpose: None,
                    correlation_id: "x".to_owned(),
                    outcome: None,
                },
            )
            .await
            .unwrap();

        (made.definition.public_id, run.public_id)
    })
    .await;
    assert_eq!(
        show("sub-sari", foreign_report.clone(), foreign_run.clone()).await,
        Err(RunRefusal::NotFound)
    );
    assert_eq!(
        show("sub-sari", report_id.clone(), foreign_run).await,
        Err(RunRefusal::NotFound)
    );
    assert_eq!(
        enqueue(&world, "sub-sari", &report, december())
            .await
            .map(|run| run.status),
        Ok(RunStatus::Queued)
    );

    // A row another tenant left in this very database is neither shown nor worked: every query names its tenant.
    let alien = in_tenant("maju-jaya", async || {
        PostgresRunRepository
            .create(
                TenantScope::of(&sentosa),
                NewRun {
                    definition_id: report.definition.id,
                    report_version: 1,
                    dataset: "employees.roster".to_owned(),
                    kind: RunKind::Run,
                    requested_by_sub: "sub-sari".to_owned(),
                    params: december(),
                    purpose: None,
                    correlation_id: "y".to_owned(),
                    outcome: None,
                },
            )
            .await
            .unwrap()
    })
    .await;
    assert_eq!(
        show("sub-sari", report_id.clone(), alien.public_id.clone()).await,
        Err(RunRefusal::NotFound)
    );
    execute(&world, &alien, "sub-sari").await;
    let kept = in_tenant("maju-jaya", async || {
        PostgresRunRepository
            .by_public_id(TenantScope::of(&sentosa), &alien.public_id)
            .await
            .unwrap()
            .expect("still there")
    })
    .await;
    assert_eq!(kept.status, RunStatus::Queued);
}

// The API.

/// The platform answering userinfo for the token of whichever of these people is named.
pub(super) fn bearers_of(subs: &'static [&'static str]) -> HttpFake {
    client::fake().with("sso.example.test/api/oauth/userinfo", move |request: &Request| {
        let sub = subs
            .iter()
            .find(|sub| request.has_header("authorization", &format!("Bearer {}", token_of(sub))));

        match sub {
            Some(sub) => client::response().json(json!({
                "sub": sub,
                "aud": FakePlatform::CLIENT_ID,
                "name": sub,
                "email": format!("{sub}@example.test"),
                "email_verified": true,
                "tenants": vec![sso_tenant("maju-jaya", "user")],
            })),
            None => client::response().status(401).json(json!({ "error": "invalid_token" })),
        }
    })
}

const CALLERS: [&str; 4] = ["sub-sari", "sub-cabang", "sub-dewi", "sub-budi"];

fn address(report: &Report) -> String {
    format!("/reports/{}/runs", report.definition.public_id)
}

/// Does what the queue worker does with the job the call queued.
pub(super) async fn work(queued: &queue::QueueFake) {
    let carried: Arc<Mutex<Vec<RunReportJob>>> = Arc::default();
    let seen = carried.clone();
    queued.assert_pushed_where::<RunReportJob>(move |job| {
        seen.lock().unwrap().push((**job).clone());
        true
    });
    let jobs = carried.lock().unwrap().clone();
    for job in jobs {
        job.handle().await.unwrap();
    }
}

#[laravel::test(app = create)]
async fn api_requires_idempotency_key_and_replays_202(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let world = world(&app, &platform).await;
    drop(web);
    let _api = bearers_of(&CALLERS);
    let report = saved(&world, "sub-sari", roster()).await;
    let queued = queue::fake();
    let body = json!({ "period": { "from": "2026-12-01", "to": "2026-12-31" }, "purpose": "Rapat bulanan" });

    // No key, no run.
    let bare = app
        .post(format!("/api/v1/hrms{}", address(&report)))
        .token(token_of("sub-sari"))
        .header("accept", "application/json")
        .json(body.clone())
        .await;
    bare.assert_status(422);
    assert_eq!(api::body(&bare)["error"]["code"], "idempotency_key_required");

    let first = api::post(&app, "sub-sari", &address(&report), "run-1", body.clone()).await;
    first.assert_status(202);
    let again = api::post(&app, "sub-sari", &address(&report), "run-1", body.clone()).await;
    again.assert_status(202);
    // The same answer, and the same run.
    assert_eq!(api::body(&first)["data"], api::body(&again)["data"]);
    let id = api::body(&first)["data"]["id"].as_str().unwrap().to_owned();
    assert_eq!(api::body(&first)["data"]["status"], "queued");
    assert_eq!(api::body(&first)["data"]["report_id"], report.definition.public_id);
    // Another body under the same key is another request.
    let other = api::post(
        &app,
        "sub-sari",
        &address(&report),
        "run-1",
        json!({ "purpose": "Lain" }),
    )
    .await;
    other.assert_status(409);

    // A report that shows nothing of a person cannot be asked about one's gender.
    let slim = saved(&world, "sub-cabang", spec("employees.roster", &["department"])).await;
    let asked =
        json!({ "filters": [{ "op": "is", "field": "gender", "value": { "type": "text", "value": "female" } }] });
    let refused = api::post(&app, "sub-cabang", &address(&slim), "run-s", asked).await;
    refused.assert_status(422);
    assert_eq!(api::body(&refused)["error"]["code"], "validation_failed");
    let runs = in_tenant("maju-jaya", async || {
        crate::domains::analytics::infrastructure::records::AnalyticsReportRun::query()
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(runs.len(), 1);

    // The worker takes the job; the call that reads says how it went.
    let path = format!("{}/{id}", address(&report));
    assert_eq!(
        api::body(&api::get(&app, "sub-sari", &path).await)["data"]["status"],
        "queued"
    );
    work(&queued).await;
    let read = api::get(&app, "sub-sari", &path).await;
    read.assert_ok();
    let data = &api::body(&read)["data"];
    assert_eq!(data["status"], "succeeded");
    assert_eq!(data["row_count"], 8);
    assert_eq!(data["output_available"], true);
    assert_eq!(data["effective_scope"]["audience"], "company");
    assert_eq!(data["lineage"]["certification"], "uncertified");
    assert_eq!(data["certification"], "uncertified");
    // The path of the vault is nobody's to know.
    assert!(!read.text().contains("tenants/"), "{}", read.text());
    assert!(data.get("output_file").is_none());
}

#[laravel::test(app = create)]
async fn api_filter_cannot_widen_scope_and_the_body_has_no_place_for_a_tenant(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let world = world(&app, &platform).await;
    drop(web);
    let _api = bearers_of(&CALLERS);
    let report = saved(&world, "sub-cabang", roster()).await;
    let queued = queue::fake();

    let filter = json!([{ "op": "is", "field": "branch_id", "value": { "type": "int", "value": world.timur } }]);
    let made = api::post(
        &app,
        "sub-cabang",
        &address(&report),
        "run-b",
        json!({ "filters": filter }),
    )
    .await;
    made.assert_status(202);
    let id = api::body(&made)["data"]["id"].as_str().unwrap().to_owned();
    work(&queued).await;
    let read = api::get(&app, "sub-cabang", &format!("{}/{id}", address(&report))).await;
    let data = &api::body(&read)["data"];
    assert_eq!(data["status"], "succeeded");
    assert_eq!(data["row_count"], 0);
    assert_eq!(data["effective_scope"]["branches"], json!([world.barat]));
    assert_eq!(data["effective_scope"]["audience"], "branches");

    // Nowhere to say a tenant, a branch or a view; and no field outside the report's dataset.
    for (key, body) in [
        ("run-t", json!({ "tenant_id": 1 })),
        ("run-c", json!({ "branch_ids": [world.timur] })),
        ("run-v", json!({ "audience": "company" })),
        (
            "run-f",
            json!({ "filters": [{ "op": "is", "field": "tenant_id", "value": { "type": "int", "value": 1 } }] }),
        ),
        (
            "run-n",
            json!({ "filters": [{ "op": "is", "field": "branch_id", "tenant_id": 1, "value": { "type": "int", "value": 1 } }] }),
        ),
        (
            "run-p",
            json!({ "period": { "from": "2026-12-31", "to": "2026-12-01" } }),
        ),
    ] {
        let refused = api::post(&app, "sub-cabang", &address(&report), key, body.clone()).await;
        refused.assert_status(422);
        assert_eq!(api::body(&refused)["error"]["code"], "validation_failed", "{body}");
    }
    let runs = in_tenant("maju-jaya", async || {
        crate::domains::analytics::infrastructure::records::AnalyticsReportRun::query()
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(runs.len(), 1);
}

#[laravel::test(app = create)]
async fn api_hides_other_peoples_runs_and_needs_the_view(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let world = world(&app, &platform).await;
    drop(web);
    let _api = bearers_of(&CALLERS);
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();

    let made = api::post(&app, "sub-sari", &address(&report), "run-a", json!({})).await;
    made.assert_status(202);
    let id = api::body(&made)["data"]["id"].as_str().unwrap().to_owned();
    let path = format!("{}/{id}", address(&report));

    api::get(&app, "sub-sari", &path).await.assert_ok();
    // Someone else, who may look at analytics, finds nothing; so does a call for a made-up run.
    let stranger = api::get(&app, "sub-cabang", &path).await;
    stranger.assert_status(404);
    assert_eq!(api::body(&stranger)["error"]["code"], "not_found");
    api::get(&app, "sub-sari", &format!("{}/no-such-run", address(&report)))
        .await
        .assert_status(404);
    // A private report of someone else is not there to be run.
    api::post(&app, "sub-cabang", &address(&report), "run-x", json!({}))
        .await
        .assert_status(404);
    // Someone who holds no analytics view may neither ask nor read.
    api::post(&app, "sub-budi", &address(&report), "run-y", json!({}))
        .await
        .assert_status(403);
    api::get(&app, "sub-budi", &path).await.assert_status(403);
    // No token, nothing.
    app.get(format!("/api/v1/hrms{path}"))
        .header("accept", "application/json")
        .await
        .assert_status(401);
}

#[allow(dead_code)]
fn _kept(_: &User) {}

// A run whose job is gone.

const JOBS: &str = include_str!("../application/jobs.rs");

#[laravel::test(app = create)]
async fn a_run_that_outlived_its_job_is_given_up_and_no_other_is(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let waits = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    let begun = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    // A job took the second and died: it is running, and nothing will finish it.
    let taken = in_tenant("maju-jaya", async || {
        ports()
            .runs()
            .claim(TenantScope::of(&world.tenant), &begun.public_id)
            .await
            .unwrap()
    })
    .await;
    assert!(taken.is_some());
    let done = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    execute(&world, &done, "sub-sari").await;
    let sweep = || async {
        in_tenant("maju-jaya", async || {
            run_reports::sweep_stuck(&ports(), &world.tenant).await.unwrap()
        })
        .await
    };

    app.travel(19.minutes());
    assert_eq!(sweep().await, 0);
    assert_eq!(row_of(&waits).await.status, RunStatus::Queued);
    assert_eq!(row_of(&begun).await.status, RunStatus::Running);

    app.travel(2.minutes());
    let written = audited().await.len();
    assert_eq!(sweep().await, 2);
    for run in [&waits, &begun] {
        let gone = row_of(run).await;
        assert_eq!(gone.status, RunStatus::Failed);
        assert_eq!(gone.error.as_deref(), Some(RunRefusal::TimedOut.message().as_str()));
        assert!(gone.finished_at.is_some());
        assert!(gone.output_file.is_none());
    }
    assert_eq!(row_of(&done).await.status, RunStatus::Succeeded);
    assert!(row_of(&done).await.output_file.is_some());
    assert_eq!(audited().await.len(), written + 2);
    // Nothing is left to give up, and the one who had it queued is told no more than a fixed sentence.
    assert_eq!(sweep().await, 0);
    assert!(!RunRefusal::TimedOut.message().contains("sub-sari"));

    // The job that comes late finds a run that is not queued, and makes no file.
    execute(&world, &waits, "sub-sari").await;
    let late = row_of(&waits).await;
    assert_eq!(late.status, RunStatus::Failed);
    assert!(late.output_file.is_none());
}

#[laravel::test(app = create)]
async fn a_run_that_moved_after_it_was_listed_is_not_given_up(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    app.travel(21.minutes());
    let scope = TenantScope::of(&world.tenant);
    let before = laravel::now().timestamp() - 20.minutes();

    let listed = in_tenant("maju-jaya", async || ports().runs().stale(scope, before).await.unwrap()).await;
    assert_eq!(listed.len(), 1);
    // A job takes it between the listing and the giving up.
    in_tenant("maju-jaya", async || {
        ports().runs().claim(scope, &run.public_id).await.unwrap().unwrap();
    })
    .await;

    let held = in_tenant("maju-jaya", async || {
        ports().runs().hold_stale(scope, run.id, before).await.unwrap()
    })
    .await;
    assert!(held.is_none());
    assert_eq!(row_of(&run).await.status, RunStatus::Running);
}

#[laravel::test(app = create)]
async fn sweeping_is_on_the_schedule_and_waits_twice_what_a_job_may_take(app: Application) {
    // The time is twice the timeout the job is given, and the job says what that is.
    assert!(JOBS.contains(r#"#[job(name = "analytics:run-report", tries = 1, timeout = 600.seconds())]"#));
    assert_eq!(crate::domains::analytics::STUCK_AFTER_MINUTES, 2 * 600 / 60);

    let listed = app.command("schedule:list").await;
    listed
        .assert_successful()
        .assert_output_contains("analytics:sweep-runs");
    let line = listed
        .output()
        .lines()
        .find(|line| line.contains("analytics:sweep-runs"))
        .expect("a line for the sweep");
    assert!(line.contains("*/5"), "{line}");
}

#[laravel::test(app = create)]
async fn the_sweep_command_gives_up_the_stuck_runs_of_every_tenant(app: Application) {
    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", roster()).await;
    let _queued = queue::fake();
    let run = enqueue(&world, "sub-sari", &report, december()).await.unwrap();
    app.travel(21.minutes());

    app.command("analytics:sweep-runs")
        .await
        .assert_successful()
        .assert_output_contains("1 run yang macet dihentikan");

    assert_eq!(row_of(&run).await.status, RunStatus::Failed);
}

// The most rows one run, one preview and one export may hold.

/// `count` rows of leave balances, as a feed would give them: the smallest dataset that a report may list.
pub(super) fn balances(count: usize) -> Vec<Row> {
    (0..count)
        .map(|n| {
            Row::new([
                ("employee_id", Value::Int(i64::try_from(n).unwrap())),
                ("number", Value::Text("E".into())),
                ("name", Value::Text("N".into())),
                ("department", Value::Null),
                ("branch_id", Value::Null),
                ("branch", Value::Null),
                ("leave_type", Value::Text("tahunan".into())),
                ("balance_halves", Value::Int(1)),
                ("expired_halves", Value::Int(0)),
            ])
        })
        .collect()
}

fn leave_report() -> ReportSpec {
    spec("leave.balances", &["number", "balance_halves"])
}

fn feeding(rows: usize) -> Wired {
    wired(Feeding {
        canned: vec![("leave.balances", balances(rows))],
        ..Feeding::default()
    })
}

#[test]
fn the_limit_is_one_number_and_the_sentence_says_it_in_words() {
    use crate::domains::analytics::{AnalyticsRefusal, ROW_LIMIT, TOO_MANY_ROWS};

    assert_eq!(ROW_LIMIT, 100_000);
    assert_eq!(
        TOO_MANY_ROWS,
        "Hasilnya lebih dari 100.000 baris: persempit filter atau periode."
    );
    assert!(TOO_MANY_ROWS.contains("100.000"));
    // Every refusal that speaks of it speaks the same sentence, and every dataset holds the same number.
    assert_eq!(AnalyticsRefusal::TooManyRows.message(), TOO_MANY_ROWS);
    assert_eq!(RunRefusal::TooManyRows.message(), TOO_MANY_ROWS);
    assert_eq!(
        crate::domains::analytics::ExportRefusal::TooManyRows.message(),
        TOO_MANY_ROWS
    );
    for each in crate::domains::analytics::datasets() {
        assert_eq!(each.max_rows, ROW_LIMIT, "{}", each.key);
    }
    // It does not say what is refused, nor of whom.
    for word in ["leave", "employees", "payroll", "dataset", "E-"] {
        assert!(!TOO_MANY_ROWS.to_lowercase().contains(word), "{word}");
    }
}

#[laravel::test(app = create)]
async fn a_preview_of_the_limit_is_shown_and_one_row_more_is_refused(app: Application) {
    use crate::domains::analytics::{ROW_LIMIT, TOO_MANY_ROWS};

    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", leave_report()).await;
    let actor = user("sub-sari").await;

    let exactly = feeding(ROW_LIMIT);
    let shown = in_tenant("maju-jaya", async || {
        run_reports::preview(&exactly, &world.tenant, &actor, asking(&report, december()))
            .await
            .unwrap()
    })
    .await
    .expect("a preview of exactly the limit");
    assert_eq!(shown.total, ROW_LIMIT);
    assert_eq!(shown.run.row_count, Some(100_000));
    drop(exactly);

    let over = feeding(ROW_LIMIT + 1);
    let refused = in_tenant("maju-jaya", async || {
        run_reports::preview(&over, &world.tenant, &actor, asking(&report, december()))
            .await
            .unwrap()
    })
    .await
    .expect_err("one row over the limit");
    assert_eq!(refused, RunRefusal::TooManyRows);
    assert_eq!(refused.message(), TOO_MANY_ROWS);
}

#[laravel::test(app = create)]
async fn a_run_over_the_limit_fails_with_the_fixed_sentence_and_makes_no_file(app: Application) {
    use crate::domains::analytics::{ROW_LIMIT, TOO_MANY_ROWS};

    let _disk = storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", leave_report()).await;
    let actor = user("sub-sari").await;
    let _queued = queue::fake();

    let run_with = async |rows: usize| {
        let ports = feeding(rows);
        let run = in_tenant("maju-jaya", async || {
            let run = run_reports::enqueue(&ports, &world.tenant, &actor, asking(&report, december()))
                .await
                .unwrap()
                .unwrap();
            run_reports::execute(&ports, &world.tenant, &run.public_id, "sub-sari")
                .await
                .unwrap();

            run
        })
        .await;

        row_of(&run).await
    };

    let fits = run_with(ROW_LIMIT).await;
    assert_eq!(fits.status, RunStatus::Succeeded);
    assert_eq!(fits.row_count, Some(100_000));
    assert!(fits.output_file.is_some());

    let over = run_with(ROW_LIMIT + 1).await;
    assert_eq!(over.status, RunStatus::Failed);
    assert_eq!(over.error.as_deref(), Some(TOO_MANY_ROWS));
    assert!(over.output_file.is_none() && over.row_count.is_none());
}

#[laravel::test(app = create)]
async fn what_a_between_filter_leaves_is_what_counts_against_the_limit(app: Application) {
    use crate::domains::analytics::ROW_LIMIT;

    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let report = saved(&world, "sub-sari", leave_report()).await;
    let actor = user("sub-sari").await;
    let mut rows = balances(ROW_LIMIT + 1);
    // All but five of them are out of the range that is asked for.
    for (n, row) in rows.iter_mut().enumerate() {
        if n < 5 {
            *row = row.clone().with("balance_halves", Value::Int(10));
        }
    }
    let ports = wired(Feeding {
        canned: vec![("leave.balances", rows)],
        ..Feeding::default()
    });
    let narrowed = RunParams {
        filters: vec![ReportFilter::Between {
            field: "balance_halves".to_owned(),
            from: Operand::Int(5),
            to: Operand::Int(20),
        }],
        ..december()
    };

    let shown = in_tenant("maju-jaya", async || {
        run_reports::preview(&ports, &world.tenant, &actor, asking(&report, narrowed))
            .await
            .unwrap()
    })
    .await
    .expect("narrowed below the limit");

    assert_eq!(shown.total, 5);
}

#[laravel::test(app = create)]
async fn reading_a_dataset_holds_to_the_same_limit_and_a_card_that_needs_more_says_so_alone(app: Application) {
    use crate::domains::analytics::{AnalyticsRefusal, ROW_LIMIT};

    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    let actor = user("sub-sari").await;
    let query = FeedQuery::new(Period {
        from: day("2026-12-01"),
        to: day("2026-12-31"),
    });
    let read = async |rows: usize| {
        let ports = feeding(rows);
        in_tenant("maju-jaya", async || {
            read_dataset::run(
                &ports,
                &world.tenant,
                &actor,
                dataset("leave.balances").unwrap(),
                &query,
            )
            .await
            .unwrap()
        })
        .await
        .map(|dataset| dataset.rows.len())
    };

    assert_eq!(read(ROW_LIMIT).await, Ok(100_000));
    assert_eq!(read(ROW_LIMIT + 1).await, Err(AnalyticsRefusal::TooManyRows));
}
