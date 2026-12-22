//! Custom reports: what a report may name, what a request may carry, how a report is saved as a
//! version that is never changed, and who may open, share and put away which.

use std::sync::atomic::{AtomicBool, Ordering};

use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::domains::analytics::application::ports::{Holders, Journal, Ports};
use crate::domains::analytics::delivery::http::requests::{ReportAction, SaveReportForm, ShareReportForm};
use crate::domains::analytics::delivery::http::responses::ReportView;
use crate::domains::analytics::domain::anomaly::Privilege;
use crate::domains::analytics::infrastructure::audiences::ReaderAudiences;
use crate::domains::analytics::infrastructure::bell_team::BellTeam;
use crate::domains::analytics::infrastructure::feeds::SourceFeeds;
use crate::domains::analytics::infrastructure::platform_accounts::PlatformAccounts;
use crate::domains::analytics::infrastructure::postgres_anomaly_repository::PostgresAnomalyRepository;
use crate::domains::analytics::infrastructure::postgres_audit_reader::PostgresAuditReader;
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::infrastructure::postgres_governance_repository::PostgresGovernanceRepository;
use crate::domains::analytics::infrastructure::postgres_grant_repository::PostgresGrantRepository;
use crate::domains::analytics::infrastructure::postgres_report_repository::PostgresReportRepository;
use crate::domains::analytics::infrastructure::postgres_run_repository::PostgresRunRepository;
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::infrastructure::records::AnalyticsReportVersion;
use crate::domains::analytics::infrastructure::run_files::SealedOutputs;
use crate::domains::analytics::infrastructure::tenant_journal::TenantJournal;
use crate::domains::analytics::infrastructure::viewers::ReaderViewers;
use crate::domains::analytics::{
    AggregateFn, Aggregation, AuditEntry, Classification, Direction, Operand, Order, ReportFilter, ReportRefusal,
    ReportRepository as _, ReportSpec, SaveReport, Visibility, allowlist, allowlists, class_of, manage_reports,
    validate,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{create, in_tenant, tenant_id};

fn spec(dataset: &str, fields: &[&str]) -> ReportSpec {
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

fn roster(fields: &[&str]) -> ReportSpec {
    spec("employees.roster", fields)
}

fn checked(spec: &ReportSpec) -> Result<crate::domains::analytics::Checked, ReportRefusal> {
    validate(spec, &allowlist(&spec.dataset).expect("a dataset with a list"))
}

fn text(word: &str) -> Operand {
    Operand::Text(word.to_owned())
}

fn is(field: &str, value: Operand) -> ReportFilter {
    ReportFilter::Is {
        field: field.to_owned(),
        value,
    }
}

fn one_of(field: &str, values: Vec<Operand>) -> ReportFilter {
    ReportFilter::In {
        field: field.to_owned(),
        values,
    }
}

fn between(field: &str, from: Operand, to: Operand) -> ReportFilter {
    ReportFilter::Between {
        field: field.to_owned(),
        from,
        to,
    }
}

fn day(text: &str) -> Operand {
    Operand::Date(text.parse().unwrap())
}

fn summary(dataset: &str, group_by: &[&str], aggregates: Vec<Aggregation>) -> ReportSpec {
    ReportSpec {
        group_by: group_by.iter().map(|name| (*name).to_owned()).collect(),
        aggregates,
        ..spec(dataset, &[])
    }
}

fn count() -> Aggregation {
    Aggregation {
        function: AggregateFn::Count,
        field: None,
    }
}

fn of(function: AggregateFn, field: &str) -> Aggregation {
    Aggregation {
        function,
        field: Some(field.to_owned()),
    }
}

// What a report may name.

#[test]
fn restricted_fields_are_never_selectable() {
    let forbidden = [
        "nik", "npwp", "bpjs", "rekening", "account", "bank", "iban", "base_pay", "basic", "salary", "gaji",
        "passport", "ktp", "tax_id",
    ];
    assert_eq!(allowlists().len(), crate::domains::analytics::datasets().len());
    for dataset in crate::domains::analytics::datasets() {
        for spec in dataset.fields {
            for word in forbidden {
                assert!(
                    !spec.name.contains(word),
                    "{}.{} names a restricted thing",
                    dataset.key,
                    spec.name
                );
            }
        }
    }
    for list in allowlists() {
        for name in list.names() {
            assert!(
                list.field(name).is_some(),
                "{} lists `{name}`, which the dataset does not publish",
                list.key()
            );
            for word in forbidden {
                assert!(!name.contains(word), "{} offers `{name}` to reports", list.key());
            }
            // Opaque identifiers stay with the datasets; a branch may be filtered by.
            assert!(
                *name == "branch_id" || !name.ends_with("_id"),
                "{} offers the identifier `{name}`",
                list.key()
            );
        }
        // Whatever a list offers is of a class a report knows; there is no other to be.
        assert!(list.fields().all(|field| {
            matches!(
                field.class,
                Classification::Internal | Classification::Confidential | Classification::Sensitive
            )
        }));
    }
}

#[test]
fn a_dataset_not_published_has_no_list_and_a_field_not_listed_is_refused() {
    assert!(allowlist("employees.identities").is_none());
    assert!(allowlist("").is_none());

    // The roster publishes `employee_id`; a report may not name it.
    let spec = roster(&["number", "employee_id"]);
    assert_eq!(
        checked(&spec).unwrap_err(),
        ReportRefusal::UnknownField("employee_id".into())
    );
    for name in ["nik", "npwp", "bank_account", "base_pay", "tenant_id", "branch_ids"] {
        let spec = roster(&["number", name]);
        assert_eq!(checked(&spec).unwrap_err(), ReportRefusal::UnknownField(name.into()));
    }
    // Nor may a filter, a group, an aggregate or an order reach for one.
    let by_filter = ReportSpec {
        filters: vec![is("tenant_id", Operand::Int(1))],
        ..roster(&["number"])
    };
    assert_eq!(
        checked(&by_filter).unwrap_err(),
        ReportRefusal::UnknownField("tenant_id".into())
    );
    let by_group = summary("employees.roster", &["nik"], vec![count()]);
    assert_eq!(
        checked(&by_group).unwrap_err(),
        ReportRefusal::UnknownField("nik".into())
    );
    let by_sum = summary("payroll.person_figures", &[], vec![of(AggregateFn::Sum, "base_pay")]);
    assert_eq!(
        checked(&by_sum).unwrap_err(),
        ReportRefusal::UnknownField("base_pay".into())
    );
    assert!(checked(&roster(&["number", "name", "department"])).is_ok());
}

#[test]
fn class_of_a_report_is_the_highest_field_class() {
    let class = |spec: &ReportSpec| checked(spec).unwrap().class;

    assert_eq!(class(&roster(&["department", "branch"])), Classification::Internal);
    assert_eq!(class(&roster(&["department", "name"])), Classification::Confidential);
    assert_eq!(
        class(&spec("payroll.person_figures", &["number", "gross"])),
        Classification::Sensitive
    );
    // A summary of departments is internal; of what people were paid, sensitive.
    assert_eq!(
        class(&summary("employees.roster", &["department"], vec![count()])),
        Classification::Internal
    );
    assert_eq!(
        class(&summary(
            "payroll.person_figures",
            &["department"],
            vec![of(AggregateFn::Sum, "gross")]
        )),
        Classification::Sensitive
    );
    // A filter on a sensitive field tells of it, though the field is not listed.
    let narrowed = ReportSpec {
        filters: vec![between("gross", Operand::Money(1), Operand::Money(9))],
        ..spec("payroll.person_figures", &["number"])
    };
    assert_eq!(class(&narrowed), Classification::Sensitive);
    assert_eq!(class_of(&narrowed), Some(Classification::Sensitive));
    assert_eq!(class_of(&spec("nowhere.at_all", &["number"])), None);
    assert_eq!(checked(&roster(&["name", "department"])).unwrap().field_count, 2);
}

#[test]
fn filters_are_typed() {
    let with = |filter: ReportFilter| ReportSpec {
        filters: vec![filter],
        ..roster(&["number"])
    };
    let refused = |filter: ReportFilter, field: &str| {
        assert_eq!(
            checked(&with(filter)).unwrap_err(),
            ReportRefusal::BadFilter(field.into())
        );
    };

    assert!(checked(&with(is("status", text("active")))).is_ok());
    assert!(checked(&with(is("joined_on", day("2026-01-01")))).is_ok());
    assert!(checked(&with(is("age", Operand::Int(30)))).is_ok());
    assert!(checked(&with(is("branch_id", Operand::Int(3)))).is_ok());
    assert!(checked(&with(between("joined_on", day("2026-01-01"), day("2026-06-30")))).is_ok());
    assert!(checked(&with(between("age", Operand::Int(20), Operand::Int(40)))).is_ok());

    // A date for a field that holds words, and the other way round.
    refused(is("status", day("2026-01-01")), "status");
    refused(one_of("status", vec![text("active"), day("2026-01-01")]), "status");
    refused(is("joined_on", text("2026-01-01")), "joined_on");
    refused(is("age", text("30")), "age");
    refused(is("age", Operand::Money(30)), "age");
    // A range is for what has an order, and runs forwards.
    refused(between("status", text("a"), text("z")), "status");
    refused(between("joined_on", day("2026-06-30"), day("2026-01-01")), "joined_on");
    refused(between("joined_on", day("2026-01-01"), Operand::Int(3)), "joined_on");
    refused(one_of("status", Vec::new()), "status");
}

#[test]
fn a_set_over_200_values_is_refused() {
    let words = |count: usize| (0..count).map(|number| text(&format!("w{number}"))).collect::<Vec<_>>();
    let with = |values| ReportSpec {
        filters: vec![one_of("status", values)],
        ..roster(&["number"])
    };

    assert!(checked(&with(words(200))).is_ok());
    assert_eq!(
        checked(&with(words(201))).unwrap_err(),
        ReportRefusal::TooManyValues("status".into())
    );
    let money = (0..201).map(Operand::Money).collect();
    let by_money = ReportSpec {
        filters: vec![one_of("gross", money)],
        ..spec("payroll.person_figures", &["number"])
    };
    assert_eq!(
        checked(&by_money).unwrap_err(),
        ReportRefusal::TooManyValues("gross".into())
    );
}

#[test]
fn a_report_is_a_detail_or_a_summary_and_its_parts_agree() {
    let roster_summary = |group_by: &[&str], aggregates| summary("employees.roster", group_by, aggregates);

    assert_eq!(checked(&roster(&[])).unwrap_err(), ReportRefusal::Empty);
    assert_eq!(
        checked(&roster(&["number", "number"])).unwrap_err(),
        ReportRefusal::Duplicate("number".into())
    );
    let mixed = ReportSpec {
        aggregates: vec![count()],
        ..roster(&["number"])
    };
    assert_eq!(checked(&mixed).unwrap_err(), ReportRefusal::MixedShape);
    assert_eq!(
        checked(&roster_summary(&["department"], Vec::new())).unwrap_err(),
        ReportRefusal::NeedsAggregate
    );
    assert_eq!(
        checked(&roster_summary(&["department", "department"], vec![count()])).unwrap_err(),
        ReportRefusal::Duplicate("department".into())
    );

    // What a figure may be made of.
    assert!(checked(&roster_summary(&[], vec![count()])).is_ok());
    assert!(checked(&roster_summary(&["department"], vec![of(AggregateFn::Avg, "age")])).is_ok());
    assert!(checked(&roster_summary(&[], vec![of(AggregateFn::Min, "joined_on")])).is_ok());
    for bad in [
        of(AggregateFn::Sum, "status"),
        of(AggregateFn::Avg, "joined_on"),
        Aggregation {
            function: AggregateFn::Sum,
            field: None,
        },
        Aggregation {
            function: AggregateFn::Count,
            field: Some("age".into()),
        },
    ] {
        assert_eq!(
            checked(&roster_summary(&[], vec![bad.clone()])).unwrap_err(),
            ReportRefusal::BadAggregate(bad.column()),
            "{bad:?}"
        );
    }
    assert_eq!(
        checked(&roster_summary(&[], vec![count(), count()])).unwrap_err(),
        ReportRefusal::Duplicate("count".into())
    );

    // An order is by a column the report makes.
    let ordered = |spec: ReportSpec, field: &str| ReportSpec {
        order_by: vec![Order {
            field: field.to_owned(),
            direction: Direction::Desc,
        }],
        ..spec
    };
    assert!(checked(&ordered(roster(&["number", "name"]), "name")).is_ok());
    assert_eq!(
        checked(&ordered(roster(&["number"]), "name")).unwrap_err(),
        ReportRefusal::BadOrder("name".into())
    );
    let by_department = || roster_summary(&["department"], vec![count(), of(AggregateFn::Sum, "age")]);
    assert!(checked(&ordered(by_department(), "count")).is_ok());
    assert!(checked(&ordered(by_department(), "sum_age")).is_ok());
    assert!(checked(&ordered(by_department(), "department")).is_ok());
    assert_eq!(
        checked(&ordered(by_department(), "age")).unwrap_err(),
        ReportRefusal::BadOrder("age".into())
    );
    assert_eq!(
        checked(&by_department()).unwrap().columns,
        ["department", "count", "sum_age"]
    );

    // How long a run's file is kept.
    for (days, ok) in [(0, false), (1, true), (30, true), (31, false)] {
        let kept = ReportSpec {
            retain_days: Some(days),
            ..roster(&["number"])
        };
        assert_eq!(checked(&kept).is_ok(), ok, "{days} days");
    }
    // And how big a report may be.
    let many = ReportSpec {
        filters: (0..21).map(|number| is("age", Operand::Int(number))).collect(),
        ..roster(&["number"])
    };
    assert_eq!(checked(&many).unwrap_err(), ReportRefusal::TooMany("filter"));
}

// What a request may carry.

fn body() -> Json {
    json!({
        "name": "Karyawan aktif",
        "spec": {
            "dataset": "employees.roster",
            "fields": ["number", "name"],
            "filters": [
                { "op": "in", "field": "status", "values": [{ "type": "text", "value": "active" }] },
                { "op": "between", "field": "joined_on", "from": { "type": "date", "value": "2026-01-01" },
                  "to": { "type": "date", "value": "2026-12-31" } },
            ],
            "order_by": [{ "field": "name" }],
            "retain_days": 7,
        },
    })
}

fn with(mut body: Json, path: &[&str], extra: (&str, Json)) -> Json {
    let mut at = &mut body;
    for key in path {
        at = if let Ok(index) = key.parse::<usize>() {
            &mut at[index]
        } else {
            &mut at[*key]
        };
    }
    at[extra.0] = extra.1;

    body
}

/// Whether a body is taken: the form, and what it says a report is made of.
fn taken(body: Json) -> bool {
    serde_json::from_value::<SaveReportForm>(body).is_ok_and(|form| form.spec().is_ok())
}

#[test]
fn unknown_field_in_request_is_refused() {
    let form: SaveReportForm = serde_json::from_value(body()).unwrap();
    let spec = form.spec().unwrap();
    assert_eq!(spec.fields, ["number", "name"]);
    assert_eq!(spec.filters.len(), 2);
    assert_eq!(spec.order_by[0].direction, Direction::Asc);
    assert!(taken(body()));
    assert!(taken(with(body(), &[], ("tenant", json!("maju-jaya")))));

    // A tenant, a branch or anything else the types do not have, at any depth, refuses the whole body.
    for (path, key) in [
        (vec![], "tenant_id"),
        (vec![], "branch_ids"),
        (vec![], "owner_sub"),
        (vec!["spec"], "tenant_id"),
        (vec!["spec"], "branch_ids"),
        (vec!["spec"], "scope"),
        (vec!["spec", "filters", "0"], "branch_ids"),
        (vec!["spec", "filters", "1"], "tenant_id"),
        (vec!["spec", "filters", "0", "values", "0"], "tenant_id"),
        (vec!["spec", "order_by", "0"], "tenant_id"),
    ] {
        let tampered = with(body(), &path, (key, json!([1])));
        assert!(!taken(tampered), "`{key}` at {path:?} was taken");
    }
    let aggregated = json!({ "name": "x", "spec": { "dataset": "employees.roster",
        "aggregates": [{ "function": "count", "tenant_id": 1 }] } });
    assert!(!taken(aggregated));

    assert!(serde_json::from_value::<ShareReportForm>(json!({ "visibility": "shared" })).is_ok());
    assert!(serde_json::from_value::<ShareReportForm>(json!({ "visibility": "shared", "tenant_id": 1 })).is_err());
    assert_eq!(
        serde_json::from_value::<ShareReportForm>(json!({ "visibility": "everyone" }))
            .unwrap()
            .visibility(),
        None
    );
    assert!(serde_json::from_value::<ReportAction>(json!({})).is_ok());
    assert!(serde_json::from_value::<ReportAction>(json!({ "branch_ids": [1] })).is_err());
}

#[test]
fn a_value_says_its_kind_and_a_spec_is_stored_as_it_was_sent() {
    // A word given as a date is not a date.
    let sent = with(
        body(),
        &["spec", "filters", "0", "values", "0"],
        ("type", json!("date")),
    );
    assert!(!taken(sent));
    let bad_day = with(body(), &["spec", "filters", "1", "from"], ("value", json!("kemarin")));
    assert!(!taken(bad_day));

    let spec = serde_json::from_value::<SaveReportForm>(body())
        .unwrap()
        .spec()
        .unwrap();
    let kept = serde_json::to_value(&spec).unwrap();
    let again: ReportSpec = serde_json::from_value(kept).unwrap();
    assert_eq!(again, spec);
    assert_eq!(
        spec.filters[1],
        between("joined_on", day("2026-01-01"), day("2026-12-31"))
    );
    assert!(allowlist("employees.roster").is_some());
}

// Saving, versions, who may.

/// Who holds `analytics.manage`, as the tests say.
struct Holding {
    manage: Vec<&'static str>,
}

impl Holders for Holding {
    async fn holding(&self, _tenant: &Tenant, wanted: &str) -> laravel::Result<Vec<String>> {
        let subs = if wanted == permission::ANALYTICS_MANAGE {
            &self.manage
        } else {
            return Ok(Vec::new());
        };

        Ok(subs.iter().map(|sub| (*sub).to_owned()).collect())
    }

    async fn privileges(&self, _tenant: &Tenant, _permissions: &[&str]) -> laravel::Result<Vec<Privilege>> {
        Ok(Vec::new())
    }
}

/// The tenant's journal, whose audit trail can be made to fail.
struct Journaling {
    audit_fails: AtomicBool,
}

impl Journal for Journaling {
    async fn audit(&self, tenant: &Tenant, actor: &User, entry: AuditEntry) -> laravel::Result<()> {
        if self.audit_fails.load(Ordering::SeqCst) {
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
        payload: Json,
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
    holders: Holding,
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
    type Holders = Holding;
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

fn wired(manage: &[&'static str]) -> Wired {
    Wired {
        certifications: PostgresCertificationRepository,
        settings: PostgresSettingsRepository,
        reports: PostgresReportRepository,
        runs: PostgresRunRepository,
        outputs: SealedOutputs,
        accounts: PlatformAccounts,
        journal: Journaling {
            audit_fails: AtomicBool::new(false),
        },
        holders: Holding {
            manage: manage.to_vec(),
        },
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

async fn tenant(slug: &str) -> Tenant {
    create!(Tenant {
        sso_tenant_id: tenant_id(slug),
        name: slug,
    })
    .await
    .unwrap()
}

async fn person(sub: &str) -> User {
    create!(User {
        sub: sub,
        name: sub,
        email: format!("{sub}@example.test"),
    })
    .await
    .unwrap()
}

async fn audited(action: &str) -> Vec<AuditEvent> {
    AuditEvent::query()
        .filter(AuditEvent::action.eq(action))
        .order_by(AuditEvent::id.asc())
        .get()
        .await
        .unwrap()
}

async fn published(name: &str) -> Vec<OutboxEvent> {
    OutboxEvent::query()
        .filter(OutboxEvent::name.eq(name))
        .order_by(OutboxEvent::id.asc())
        .get()
        .await
        .unwrap()
}

fn saving(name: &str, spec: ReportSpec) -> SaveReport {
    SaveReport {
        id: None,
        name: name.to_owned(),
        spec,
    }
}

fn revising(id: &str, name: &str, spec: ReportSpec) -> SaveReport {
    SaveReport {
        id: Some(id.to_owned()),
        name: name.to_owned(),
        spec,
    }
}

#[laravel::test(app = create)]
async fn saving_writes_audit_and_event(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana"]);
        let spec = ReportSpec {
            filters: vec![
                is("status", text("rahasia-aktif")),
                between("joined_on", day("2026-01-01"), day("2026-06-30")),
            ],
            ..roster(&["number", "name", "department"])
        };

        let saved = manage_reports::save(&ports, &tenant, &ana, saving("Karyawan aktif", spec.clone()))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(saved.version.version, 1);
        assert_eq!(saved.version.spec, spec);
        assert_eq!(saved.definition.visibility, Visibility::Private);
        assert_eq!(saved.definition.owner_sub, "sub-ana");
        assert_eq!(saved.version.created_by_sub, "sub-ana");
        assert!(!saved.definition.public_id.is_empty());
        let id = saved.definition.public_id.clone();

        let trail = audited("analytics.report_saved").await;
        assert_eq!(trail.len(), 1);
        assert_eq!(trail[0].actor_sub.as_deref(), Some("sub-ana"));
        assert_eq!(
            trail[0].subject.as_deref(),
            Some(format!("analytics_report:{id}").as_str())
        );
        // The name, the version and how many fields; not what the filters hold.
        assert_eq!(
            trail[0].meta.0,
            json!({ "report": id, "name": "Karyawan aktif", "version": 1, "fields": 3 })
        );
        assert!(!trail[0].meta.0.to_string().contains("rahasia-aktif"));
        assert!(!trail[0].meta.0.to_string().contains("2026-06-30"));

        let events = published("hrms.analytics.report_saved.v1").await;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].subject, format!("analytics_report:{id}"));
        assert_eq!(
            events[0].payload.0,
            json!({ "report_id": id, "version": 1, "dataset": "employees.roster",
                    "class": "confidential", "visibility": "private" })
        );
        assert!(!events[0].payload.0.to_string().contains("rahasia-aktif"));
        assert!(!events[0].payload.0.to_string().contains("Karyawan aktif"));
    })
    .await;
}

#[laravel::test(app = create)]
async fn editing_creates_a_new_version_and_old_runs_keep_theirs(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana"]);
        let first = roster(&["number", "name"]);
        let saved = manage_reports::save(&ports, &tenant, &ana, saving("Daftar", first.clone()))
            .await
            .unwrap()
            .unwrap();
        let id = saved.definition.public_id.clone();
        let original = manage_reports::open_version(&ports, &tenant, &ana, &id, 1)
            .await
            .unwrap()
            .unwrap();

        let second = roster(&["number", "name", "department"]);
        let edited = manage_reports::save(&ports, &tenant, &ana, revising(&id, "Daftar", second.clone()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(edited.version.version, 2);
        assert_eq!(edited.definition.public_id, id);
        assert_eq!(edited.version.spec, second);

        // The latest is the second, and the first is as it was, down to when it was written.
        let latest = manage_reports::open(&ports, &tenant, &ana, &id).await.unwrap().unwrap();
        assert_eq!(latest.version.version, 2);
        let old = manage_reports::open_version(&ports, &tenant, &ana, &id, 1)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(old.version, original.version);
        assert_eq!(old.version.spec, first);
        let missing = manage_reports::open_version(&ports, &tenant, &ana, &id, 3)
            .await
            .unwrap();
        assert_eq!(missing.unwrap_err(), ReportRefusal::NotFound);

        // The same content again is not a new version, and writes no line and no event.
        let again = manage_reports::save(&ports, &tenant, &ana, revising(&id, "Daftar", second.clone()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again.version.version, 2);
        assert_eq!(audited("analytics.report_saved").await.len(), 2);
        assert_eq!(published("hrms.analytics.report_saved.v1").await.len(), 2);

        // A new name alone is kept on the report, with a line and without a version or an event.
        let renamed = manage_reports::save(&ports, &tenant, &ana, revising(&id, "Daftar baru", second))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(renamed.version.version, 2);
        assert_eq!(renamed.definition.name, "Daftar baru");
        assert_eq!(audited("analytics.report_saved").await.len(), 3);
        assert_eq!(published("hrms.analytics.report_saved.v1").await.len(), 2);
        assert_eq!(AnalyticsReportVersion::query().get().await.unwrap().len(), 2);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_refused_save_writes_nothing(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana"]);
        let refuse = async |command: SaveReport| {
            manage_reports::save(&ports, &tenant, &ana, command)
                .await
                .unwrap()
                .unwrap_err()
        };

        assert_eq!(
            refuse(saving("Salah", roster(&["number", "nik"]))).await,
            ReportRefusal::UnknownField("nik".into())
        );
        assert_eq!(
            refuse(saving("Salah", spec("nowhere.at_all", &["number"]))).await,
            ReportRefusal::UnknownDataset
        );
        assert_eq!(
            refuse(saving("  ", roster(&["number"]))).await,
            ReportRefusal::NameBlank
        );
        assert_eq!(
            refuse(saving(&"x".repeat(121), roster(&["number"]))).await,
            ReportRefusal::NameTooLong
        );
        assert_eq!(
            refuse(revising("tidak-ada", "Daftar", roster(&["number"]))).await,
            ReportRefusal::NotFound
        );

        assert!(
            manage_reports::list(&ports, &tenant, &ana, true)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(audited("analytics.report_saved").await.is_empty());
        assert!(published("hrms.analytics.report_saved.v1").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_audit_that_cannot_be_written_leaves_no_report(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana"]);
        ports.journal.audit_fails.store(true, Ordering::SeqCst);

        let failed = manage_reports::save(&ports, &tenant, &ana, saving("Daftar", roster(&["number"]))).await;
        assert!(failed.is_err());

        assert!(
            manage_reports::list(&ports, &tenant, &ana, true)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(published("hrms.analytics.report_saved.v1").await.is_empty());
        assert!(AnalyticsReportVersion::query().get().await.unwrap().is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn private_report_visible_only_to_owner_shared_needs_manage(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let (ana, budi, cici) = (
        person("sub-ana").await,
        person("sub-budi").await,
        person("sub-cici").await,
    );
    in_tenant("maju-jaya", async || {
        // Ana and Cici manage analytics; Budi only views.
        let ports = wired(&["sub-ana", "sub-cici"]);
        let budis = manage_reports::save(&ports, &tenant, &budi, saving("Punya Budi", roster(&["number"])))
            .await
            .unwrap()
            .unwrap();
        let budis_id = budis.definition.public_id.clone();

        // A private report is the owner's alone, even to those who manage: it is as if it were not there.
        let seen_by_ana = manage_reports::open(&ports, &tenant, &ana, &budis_id).await.unwrap();
        assert_eq!(seen_by_ana.unwrap_err(), ReportRefusal::NotFound);
        let edit_by_ana = manage_reports::save(&ports, &tenant, &ana, revising(&budis_id, "x", roster(&["name"])))
            .await
            .unwrap();
        assert_eq!(edit_by_ana.unwrap_err(), ReportRefusal::NotFound);
        let share_by_ana = manage_reports::share(&ports, &tenant, &ana, &budis_id, Visibility::Shared)
            .await
            .unwrap();
        assert_eq!(share_by_ana.unwrap_err(), ReportRefusal::NotFound);
        let archive_by_ana = manage_reports::archive(&ports, &tenant, &ana, &budis_id).await.unwrap();
        assert_eq!(archive_by_ana.unwrap_err(), ReportRefusal::NotFound);
        assert!(
            manage_reports::list(&ports, &tenant, &ana, true)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            manage_reports::list(&ports, &tenant, &budi, false).await.unwrap().len(),
            1
        );
        assert!(
            manage_reports::open(&ports, &tenant, &budi, &budis_id)
                .await
                .unwrap()
                .is_ok()
        );

        // Sharing needs `analytics.manage`; Budi does not hold it.
        let refused = manage_reports::share(&ports, &tenant, &budi, &budis_id, Visibility::Shared)
            .await
            .unwrap();
        assert_eq!(refused.unwrap_err(), ReportRefusal::NeedsManage);
        assert!(audited("analytics.report_shared").await.is_empty());

        // Ana's report becomes shared, and then others see it but may not change it.
        let anas = manage_reports::save(&ports, &tenant, &ana, saving("Punya Ana", roster(&["number", "name"])))
            .await
            .unwrap()
            .unwrap();
        let anas_id = anas.definition.public_id.clone();
        let shared = manage_reports::share(&ports, &tenant, &ana, &anas_id, Visibility::Shared)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(shared.definition.visibility, Visibility::Shared);
        let trail = audited("analytics.report_shared").await;
        assert_eq!(trail.len(), 1);
        assert_eq!(
            trail[0].meta.0,
            json!({ "report": anas_id, "from": "private", "to": "shared" })
        );
        // Sharing is no change of the figures: no event.
        assert_eq!(published("hrms.analytics.report_saved.v1").await.len(), 2);
        // Once more is not written twice.
        manage_reports::share(&ports, &tenant, &ana, &anas_id, Visibility::Shared)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(audited("analytics.report_shared").await.len(), 1);

        assert!(
            manage_reports::open(&ports, &tenant, &budi, &anas_id)
                .await
                .unwrap()
                .is_ok()
        );
        let listed = manage_reports::list(&ports, &tenant, &budi, false).await.unwrap();
        assert_eq!(listed.len(), 2, "his own and the one shared");
        let edit_by_budi = manage_reports::save(&ports, &tenant, &budi, revising(&anas_id, "x", roster(&["name"])))
            .await
            .unwrap();
        assert_eq!(edit_by_budi.unwrap_err(), ReportRefusal::NotOwner);
        let unshare_by_budi = manage_reports::share(&ports, &tenant, &budi, &anas_id, Visibility::Private)
            .await
            .unwrap();
        assert_eq!(unshare_by_budi.unwrap_err(), ReportRefusal::NotOwner);
        let archive_by_budi = manage_reports::archive(&ports, &tenant, &budi, &anas_id).await.unwrap();
        assert_eq!(archive_by_budi.unwrap_err(), ReportRefusal::NotOwner);
        let edit_by_cici = manage_reports::save(&ports, &tenant, &cici, revising(&anas_id, "x", roster(&["name"])))
            .await
            .unwrap();
        assert_eq!(edit_by_cici.unwrap_err(), ReportRefusal::NotOwner);

        // Ana is no longer one who manages: what she shared stays, but she may not keep sharing it
        // by writing it again, and may take it back.
        let now_viewing = wired(&["sub-cici"]);
        let again = manage_reports::save(
            &now_viewing,
            &tenant,
            &ana,
            revising(&anas_id, "Punya Ana", roster(&["number"])),
        )
        .await
        .unwrap();
        assert_eq!(again.unwrap_err(), ReportRefusal::NeedsManage);
        let back = manage_reports::share(&now_viewing, &tenant, &ana, &anas_id, Visibility::Private)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(back.definition.visibility, Visibility::Private);
        let hidden = manage_reports::open(&now_viewing, &tenant, &budi, &anas_id)
            .await
            .unwrap();
        assert_eq!(hidden.unwrap_err(), ReportRefusal::NotFound);
    })
    .await;
}

#[laravel::test(app = create)]
async fn another_tenant_cannot_open_a_report_by_public_id(_app: Application) {
    let (ours, theirs) = (tenant("maju-jaya").await, tenant("sentosa").await);
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana"]);
        let saved = manage_reports::save(&ports, &ours, &ana, saving("Daftar", roster(&["number"])))
            .await
            .unwrap()
            .unwrap();
        let id = saved.definition.public_id.clone();
        manage_reports::share(&ports, &ours, &ana, &id, Visibility::Shared)
            .await
            .unwrap()
            .unwrap();

        // Shared, and the right person, and the right id: but another tenant's.
        let (ours_scope, theirs_scope) = (TenantScope::of(&ours), TenantScope::of(&theirs));
        let repository = PostgresReportRepository;
        assert!(repository.find(ours_scope, &id).await.unwrap().is_some());
        assert!(repository.find(theirs_scope, &id).await.unwrap().is_none());
        assert!(repository.find_version(theirs_scope, &id, 1).await.unwrap().is_none());
        assert!(
            repository
                .visible_to(theirs_scope, "sub-ana", true)
                .await
                .unwrap()
                .is_empty()
        );
        for outcome in [
            manage_reports::open(&ports, &theirs, &ana, &id).await.unwrap(),
            manage_reports::open_version(&ports, &theirs, &ana, &id, 1)
                .await
                .unwrap(),
            manage_reports::share(&ports, &theirs, &ana, &id, Visibility::Private)
                .await
                .unwrap(),
            manage_reports::archive(&ports, &theirs, &ana, &id).await.unwrap(),
            manage_reports::save(&ports, &theirs, &ana, revising(&id, "x", roster(&["name"])))
                .await
                .unwrap(),
        ] {
            assert_eq!(outcome.unwrap_err(), ReportRefusal::NotFound);
        }
        assert!(
            manage_reports::list(&ports, &theirs, &ana, true)
                .await
                .unwrap()
                .is_empty()
        );

        // The other tenant writes under the same name and the same owner and keeps its own.
        let theirs_saved = manage_reports::save(&ports, &theirs, &ana, saving("Daftar", roster(&["name"])))
            .await
            .unwrap()
            .unwrap();
        assert_ne!(theirs_saved.definition.public_id, id);
        assert_eq!(
            manage_reports::open(&ports, &ours, &ana, &id)
                .await
                .unwrap()
                .unwrap()
                .version
                .spec,
            roster(&["number"])
        );
        assert_eq!(manage_reports::list(&ports, &ours, &ana, true).await.unwrap().len(), 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn archiving_a_report_keeps_its_versions(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let (ana, cici) = (person("sub-ana").await, person("sub-cici").await);
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana", "sub-cici"]);
        let saved = manage_reports::save(&ports, &tenant, &ana, saving("Daftar", roster(&["number"])))
            .await
            .unwrap()
            .unwrap();
        let id = saved.definition.public_id.clone();
        manage_reports::share(&ports, &tenant, &ana, &id, Visibility::Shared)
            .await
            .unwrap()
            .unwrap();

        // The owner, or someone who manages when it is shared, may put it away.
        let archived = manage_reports::archive(&ports, &tenant, &cici, &id)
            .await
            .unwrap()
            .unwrap();
        assert!(archived.definition.archived_at.is_some());
        assert_eq!(archived.version.version, 1);
        let trail = audited("analytics.report_archived").await;
        assert_eq!(trail.len(), 1);
        assert_eq!(trail[0].actor_sub.as_deref(), Some("sub-cici"));
        assert_eq!(trail[0].meta.0, json!({ "report": id, "version": 1 }));
        manage_reports::archive(&ports, &tenant, &ana, &id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(audited("analytics.report_archived").await.len(), 1);

        assert!(
            manage_reports::list(&ports, &tenant, &ana, false)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            manage_reports::list(&ports, &tenant, &ana, true).await.unwrap().len(),
            1
        );
        assert!(manage_reports::open(&ports, &tenant, &ana, &id).await.unwrap().is_ok());
        assert!(
            manage_reports::open_version(&ports, &tenant, &ana, &id, 1)
                .await
                .unwrap()
                .is_ok()
        );
        let edit = manage_reports::save(&ports, &tenant, &ana, revising(&id, "x", roster(&["name"])))
            .await
            .unwrap();
        assert_eq!(edit.unwrap_err(), ReportRefusal::Archived);
        let reshare = manage_reports::share(&ports, &tenant, &ana, &id, Visibility::Private)
            .await
            .unwrap();
        assert_eq!(reshare.unwrap_err(), ReportRefusal::Archived);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_version_is_unique_per_report_and_the_tables_have_no_schedule(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana"]);
        let saved = manage_reports::save(&ports, &tenant, &ana, saving("Daftar", roster(&["number"])))
            .await
            .unwrap()
            .unwrap();

        // The database itself refuses a second version 1 of the same report.
        let twice = laravel::db::query!(
            "INSERT INTO analytics_report_versions (tenant_id, definition_id, version, dataset, fields, filters, \
             group_by, aggregates, order_by, created_by_sub) \
             SELECT tenant_id, definition_id, version, dataset, fields, filters, group_by, aggregates, order_by, \
             created_by_sub FROM analytics_report_versions"
        )
        .statement()
        .await;
        assert!(twice.is_err(), "a second version 1 was written");
        assert_eq!(
            manage_reports::open(&ports, &tenant, &ana, &saved.definition.public_id)
                .await
                .unwrap()
                .unwrap()
                .version
                .version,
            1
        );

        for (table, expected) in [
            (
                "analytics_report_definitions",
                "archived_at,created_at,id,name,owner_sub,public_id,tenant_id,updated_at,visibility",
            ),
            (
                "analytics_report_versions",
                "aggregates,created_at,created_by_sub,dataset,definition_id,fields,filters,group_by,id,order_by,\
                 retain_days,tenant_id,updated_at,version",
            ),
        ] {
            let columns = laravel::db::query!(
                "SELECT string_agg(column_name::text, ',' ORDER BY column_name) FROM information_schema.columns \
                 WHERE table_schema = 'hrms' AND table_name = {table}"
            )
            .scalar::<String>()
            .await
            .unwrap()
            .unwrap();
            assert_eq!(columns, expected, "{table}");
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_view_tells_the_viewer_whether_it_is_theirs_and_not_whose_it_is(_app: Application) {
    use crate::domains::analytics::{Definition, Report, Version};

    let report = Report {
        definition: Definition {
            id: 1,
            public_id: "abc".into(),
            name: "Daftar".into(),
            owner_sub: "sub-ana".into(),
            visibility: Visibility::Shared,
            archived_at: None,
            created_at: laravel::now().into(),
        },
        version: Version {
            version: 2,
            spec: roster(&["number", "name"]),
            created_by_sub: "sub-ana".into(),
            created_at: laravel::now().into(),
        },
    };

    let mine = serde_json::to_value(ReportView::of(&report, "sub-ana")).unwrap();
    let theirs = serde_json::to_value(ReportView::of(&report, "sub-budi")).unwrap();

    assert_eq!(mine["mine"], json!(true));
    assert_eq!(theirs["mine"], json!(false));
    assert_eq!(mine["class"], json!("confidential"));
    assert_eq!(mine["version"], json!(2));
    assert!(!theirs.to_string().contains("sub-ana"));
    assert!(theirs.get("tenant_id").is_none());
}
