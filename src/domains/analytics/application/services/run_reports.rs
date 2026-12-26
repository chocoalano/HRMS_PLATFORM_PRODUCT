//! Running a report: a preview now, or a run that a job makes into a file. What a run reads is the
//! asker's own view, worked out again each time it reads, and the client's filters only narrow it.

use std::collections::BTreeSet;

use laravel::time::ToSpan;
use serde_json::{Value as Json, json};

use crate::domains::analytics::application::commands::RunReport;
use crate::domains::analytics::application::jobs::RunReportJob;
use crate::domains::analytics::application::ports::{Accounts, Journal, Outputs, Ports};
use crate::domains::analytics::application::services::{derive_audience, manage_reports, read_dataset};
use crate::domains::analytics::domain::dataset::{Condition, FeedQuery, Filter, Period, Row, Value};
use crate::domains::analytics::domain::datasets::allowlist;
use crate::domains::analytics::domain::metrics::catalog;
use crate::domains::analytics::domain::report::{Report, ReportFilter, ReportRefusal, check_filters, validate};
use crate::domains::analytics::domain::repositories::{
    CertificationRepository, ReportRepository, RunRepository, SettingsRepository,
};
use crate::domains::analytics::domain::run::{
    EffectiveScope, Label, NewRun, Outcome, PREVIEW_ROWS, PURPOSE_LENGTH, Run, RunKind, RunParams, RunPeriod,
    RunRefusal, RunStatus, STUCK_AFTER_MINUTES, Table, between, label_of, shape,
};
use crate::domains::analytics::domain::{AuditAction, AuditEntry};
use crate::shared::auth::User;
use crate::shared::events::correlation_id;
use crate::shared::files::spreadsheet::{csv_bytes, safe_cell};
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// What a preview shows: a few rows, and how many there are.
#[derive(Clone, Debug)]
pub struct Previewed {
    pub run: Run,
    pub table: Table,
    /// How many rows the whole report has.
    pub total: usize,
}

/// A table, the view it was read through, and where it came from.
struct Made {
    table: Table,
    scope: EffectiveScope,
    as_of: laravel::time::Timestamp,
    lineage: Json,
    label: Label,
}

fn subject(run: &Run) -> String {
    format!("analytics_run:{}", run.public_id)
}

/// The report the person may run, at the version asked for, with what the run will be given.
async fn prepare(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    command: &RunReport,
) -> laravel::Result<Result<(Report, RunParams), RunRefusal>> {
    let found = match command.version {
        Some(version) => manage_reports::open_version(ports, tenant, actor, &command.report_id, version).await?,
        None => manage_reports::open(ports, tenant, actor, &command.report_id).await?,
    };
    let Ok(report) = found else {
        return Ok(Err(RunRefusal::NotFound));
    };
    if report.definition.archived_at.is_some() {
        return Ok(Err(RunRefusal::Archived));
    }
    if command
        .purpose
        .as_deref()
        .is_some_and(|purpose| purpose.chars().count() > PURPOSE_LENGTH)
    {
        return Ok(Err(RunRefusal::PurposeTooLong));
    }

    let today = tenancy::today();
    let period = command.params.period.unwrap_or(RunPeriod {
        from: today.first_of_month(),
        to: today,
    });
    let period = match period.check() {
        Ok(period) => period,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let params = RunParams {
        period: Some(period),
        filters: command.params.filters.clone(),
    };
    if let Err(refusal) = vet(&report, &params) {
        return Ok(Err(refusal));
    }

    Ok(Ok((report, params)))
}

/// Whether the saved report and the client's filters still pass what a report must.
fn vet(report: &Report, params: &RunParams) -> Result<(), RunRefusal> {
    let spec = &report.version.spec;
    let allowed = allowlist(&spec.dataset).ok_or(RunRefusal::Report(ReportRefusal::UnknownDataset))?;
    let checked = validate(spec, &allowed).map_err(RunRefusal::Report)?;

    check_filters(&params.filters, &allowed, checked.class).map_err(|refusal| match refusal {
        ReportRefusal::UnknownField(name) | ReportRefusal::BadFilter(name) => RunRefusal::BadFilter(name),
        other => RunRefusal::Report(other),
    })
}

/// What the feed is asked to narrow by; `between` it cannot say, and `make` applies it afterwards.
fn feed_filter(filter: &ReportFilter) -> Option<Filter> {
    match filter {
        ReportFilter::Is { field, value } => Some(Filter::new(field, Condition::Equals(value.value()))),
        ReportFilter::In { field, values } => Some(Filter::new(
            field,
            Condition::OneOf(values.iter().map(|value| value.value()).collect()),
        )),
        ReportFilter::Between { .. } => None,
    }
}

/// The payroll snapshots the rows rest on: which one, at which version of its period.
fn snapshots(rows: &[Row]) -> Vec<Json> {
    let found: BTreeSet<(i64, i64)> = rows
        .iter()
        .filter_map(|row| Some((row.int("snapshot_id")?, row.int("version")?)))
        .collect();

    found
        .into_iter()
        .map(|(id, version)| json!({ "snapshot_id": id, "period_version": version }))
        .collect()
}

/// Reads and shapes the report for the person: through their view as it is now.
async fn make(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    report: &Report,
    params: &RunParams,
) -> laravel::Result<Result<Made, RunRefusal>> {
    let scope = TenantScope::of(tenant);
    let spec = &report.version.spec;
    if let Err(refusal) = vet(report, params) {
        return Ok(Err(refusal));
    }
    let allowed = allowlist(&spec.dataset).expect("vetted: the dataset has a list");
    let Some(period) = params.period else {
        return Ok(Err(RunRefusal::BadPeriod));
    };

    // The view is worked out here, from what the person holds now; nothing that queued the run says.
    let scoped = match derive_audience::run(ports, tenant, actor).await? {
        Ok(scoped) => scoped,
        Err(refusal) => return Ok(Err(refusal.into())),
    };
    let reach = EffectiveScope {
        audience: scoped.audience,
        people: read_dataset::narrowed(scoped.people.clone()).map(|people| people.len()),
        branches: scoped.branches.clone(),
    };

    let kept = ports.certifications().all(scope).await?;
    let label = match label_of(&spec.dataset, &kept) {
        Ok(label) => label,
        Err(refusal) => return Ok(Err(refusal)),
    };

    let mut query = FeedQuery::new(Period {
        from: period.from,
        to: period.to,
    });
    for filter in spec.filters.iter().chain(&params.filters).filter_map(feed_filter) {
        query = query.with(filter);
    }
    let read = match read_dataset::read_unbounded(ports, scope, scoped, allowed.spec, &query).await? {
        Ok(read) => read,
        Err(refusal) => return Ok(Err(refusal.into())),
    };

    let narrowing: Vec<ReportFilter> = spec.filters.iter().chain(&params.filters).cloned().collect();
    let snapshot = snapshots(&read.rows);
    let read_rows = read.rows.len();
    let rows = between(&narrowing, read.rows);
    // The last narrowing there is: what is over now is refused before anything is shaped or written.
    if rows.len() > allowed.spec.max_rows {
        return Ok(Err(RunRefusal::TooManyRows));
    }
    let threshold = ports.settings().get(scope).await?.privacy_threshold;
    let table = shape(spec, &rows, threshold);

    let lineage = json!({
        "dataset": spec.dataset,
        "report_version": report.version.version,
        "period": { "from": period.from.to_string(), "to": period.to.to_string() },
        "as_of": read.lineage.as_of.to_string(),
        "rows_read": read_rows,
        "metric_versions": catalog()
            .iter()
            .filter(|metric| metric.dataset == spec.dataset)
            .map(|metric| json!({ "metric": metric.key.as_str(), "version": metric.version }))
            .collect::<Vec<_>>(),
        "snapshots": snapshot,
        "certification": label.as_str(),
    });

    Ok(Ok(Made {
        table,
        scope: reach,
        as_of: read.lineage.as_of,
        lineage,
        label,
    }))
}

fn count(rows: usize) -> u32 {
    u32::try_from(rows).unwrap_or(u32::MAX)
}

fn trail(run: &Run, report_id: &str, outcome: &Outcome) -> AuditEntry {
    AuditEntry {
        action: AuditAction::ReportRun,
        subject: subject(run),
        meta: json!({
            "run_id": run.public_id,
            "report": report_id,
            "version": run.report_version,
            "dataset": run.dataset,
            "kind": run.kind.as_str(),
            "status": outcome.status.as_str(),
            "rows": outcome.row_count.unwrap_or(0),
        }),
    }
}

/// Writes how the run ended, and the line in the trail that says so, together.
async fn conclude(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    run: &Run,
    report_id: &str,
    outcome: Outcome,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    assert!(
        run.status.can_become(outcome.status),
        "a run of {} does not become {}",
        run.status.as_str(),
        outcome.status.as_str()
    );

    laravel::db::transaction(async |_| {
        ports.runs().finish(scope, run.id, &outcome).await?;
        if let Some(actor) = actor {
            ports
                .journal()
                .audit(tenant, actor, trail(run, report_id, &outcome))
                .await?;
        }

        Ok(())
    })
    .await
}

fn failed(refusal: &RunRefusal, scope: Option<&EffectiveScope>) -> Outcome {
    Outcome {
        status: RunStatus::Failed,
        effective_scope: scope.map(|scope| serde_json::to_value(scope).unwrap_or(Json::Null)),
        row_count: None,
        as_of: None,
        lineage: None,
        certification: None,
        output_file: None,
        output_expires_at: None,
        error: Some(refusal.message()),
    }
}

/// The first rows of the report, now, with no file. The run is written down all the same.
pub async fn preview(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    command: RunReport,
) -> laravel::Result<Result<Previewed, RunRefusal>> {
    let scope = TenantScope::of(tenant);
    let (report, params) = match prepare(ports, tenant, actor, &command).await? {
        Ok(prepared) => prepared,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let made = match make(ports, tenant, actor, &report, &params).await? {
        Ok(made) => made,
        Err(refusal) => return Ok(Err(refusal)),
    };

    let total = made.table.rows.len();
    let outcome = Outcome {
        status: RunStatus::Succeeded,
        effective_scope: serde_json::to_value(&made.scope).ok(),
        row_count: Some(count(total)),
        as_of: Some(made.as_of),
        lineage: Some(made.lineage.clone()),
        certification: Some(made.label.as_str().to_owned()),
        output_file: None,
        output_expires_at: None,
        error: None,
    };
    let new = NewRun {
        definition_id: report.definition.id,
        report_version: report.version.version,
        dataset: report.version.spec.dataset.clone(),
        kind: RunKind::Preview,
        requested_by_sub: actor.sub.clone(),
        params,
        purpose: command.purpose.clone(),
        correlation_id: correlation_id(),
        outcome: Some(outcome),
    };
    let run = laravel::db::transaction(async |_| {
        let run = ports.runs().create(scope, new.clone()).await?;
        let outcome = new.outcome.as_ref().expect("a preview comes with its outcome");
        ports
            .journal()
            .audit(tenant, actor, trail(&run, &report.definition.public_id, outcome))
            .await?;

        Ok(run)
    })
    .await?;

    let mut table = made.table;
    table.rows.truncate(PREVIEW_ROWS);

    Ok(Ok(Previewed { run, table, total }))
}

/// Asks for a run: written down as queued, and handed to a job that will read as the person's view
/// is then. What can be refused now is refused now.
pub async fn enqueue(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    command: RunReport,
) -> laravel::Result<Result<Run, RunRefusal>> {
    let scope = TenantScope::of(tenant);
    let (report, params) = match prepare(ports, tenant, actor, &command).await? {
        Ok(prepared) => prepared,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Fail early what the job would fail: a view too narrow, a figure not certified.
    let spec = &report.version.spec;
    let scoped = match derive_audience::run(ports, tenant, actor).await? {
        Ok(scoped) => scoped,
        Err(refusal) => return Ok(Err(refusal.into())),
    };
    let allowed = allowlist(&spec.dataset).expect("vetted: the dataset has a list");
    if allowed.spec.open_to(scoped.audience).is_err() {
        return Ok(Err(RunRefusal::BeyondScope));
    }
    let kept = ports.certifications().all(scope).await?;
    if let Err(refusal) = label_of(&spec.dataset, &kept) {
        return Ok(Err(refusal));
    }

    let new = NewRun {
        definition_id: report.definition.id,
        report_version: report.version.version,
        dataset: spec.dataset.clone(),
        kind: RunKind::Run,
        requested_by_sub: actor.sub.clone(),
        params,
        purpose: command.purpose.clone(),
        correlation_id: correlation_id(),
        outcome: None,
    };
    let run = laravel::db::transaction(async |_| ports.runs().create(scope, new.clone()).await).await?;

    // The run is saved by now, so a queue that will not take it leaves the run as failed, not the call.
    if let Err(error) = RunReportJob::new(tenant, &run, &actor.sub).dispatch().await {
        laravel::report(error);
        let refusal = RunRefusal::NotQueued;
        conclude(
            ports,
            tenant,
            Some(actor),
            &run,
            &report.definition.public_id,
            failed(&refusal, None),
        )
        .await?;

        return Ok(Err(refusal));
    }

    Ok(Ok(run))
}

/// Does a queued run, once. A run that is not queued any more is somebody else's work or done, and is
/// left alone, so a job that comes twice makes one file.
pub async fn execute(ports: &impl Ports, tenant: &Tenant, run_id: &str, requested_by_sub: &str) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let Some(run) = laravel::db::transaction(async |_| ports.runs().claim(scope, run_id).await).await? else {
        return Ok(());
    };
    let Some(report) = ports
        .definitions()
        .find_by_definition(scope, run.definition_id, run.report_version)
        .await?
    else {
        let broken = failed(&RunRefusal::Broken, None);

        return conclude(ports, tenant, None, &run, "", broken).await;
    };
    let report_id = report.definition.public_id.clone();

    let actor = ports.accounts().user(requested_by_sub).await?;
    let Some(actor) = actor.filter(|_| run.requested_by_sub == requested_by_sub) else {
        return conclude(
            ports,
            tenant,
            None,
            &run,
            &report_id,
            failed(&RunRefusal::NotAllowed, None),
        )
        .await;
    };
    // What was asked of a report that is no longer theirs to open is not given.
    if !report.definition.is_seen_by(&actor.sub) {
        let outcome = failed(&RunRefusal::NotAllowed, None);

        return conclude(ports, tenant, Some(&actor), &run, &report_id, outcome).await;
    }

    let made = match make(ports, tenant, &actor, &report, &run.params).await {
        Ok(Ok(made)) => made,
        Ok(Err(refusal)) => {
            return conclude(ports, tenant, Some(&actor), &run, &report_id, failed(&refusal, None)).await;
        }
        Err(error) => {
            // What broke is for the log, under this run's correlation id; the person reads a fixed sentence.
            tracing::error!(run = %run.public_id, "a report run broke: {error}");
            laravel::report(error);

            return conclude(
                ports,
                tenant,
                Some(&actor),
                &run,
                &report_id,
                failed(&RunRefusal::Broken, None),
            )
            .await;
        }
    };

    let settings = ports.settings().get(scope).await?;
    let days = report
        .version
        .spec
        .retain_days
        .map_or(settings.output_retention_days, |own| {
            own.min(settings.output_retention_days)
        });
    let file = match file_of(&made.table) {
        Ok(bytes) => ports.outputs().keep(tenant, &bytes).await,
        Err(error) => Err(error),
    };
    let path = match file {
        Ok(path) => path,
        Err(error) => {
            laravel::report(error);
            let broken = failed(&RunRefusal::Broken, Some(&made.scope));

            return conclude(ports, tenant, Some(&actor), &run, &report_id, broken).await;
        }
    };

    let outcome = Outcome {
        status: RunStatus::Succeeded,
        effective_scope: serde_json::to_value(&made.scope).ok(),
        row_count: Some(count(made.table.rows.len())),
        as_of: Some(made.as_of),
        lineage: Some(made.lineage),
        certification: Some(made.label.as_str().to_owned()),
        output_file: Some(path.clone()),
        output_expires_at: Some(laravel::now().timestamp() + (24 * i64::from(days)).hours()),
        error: None,
    };
    if let Err(error) = conclude(ports, tenant, Some(&actor), &run, &report_id, outcome).await {
        // The file belongs to a run that does not say so: it is not left behind.
        if let Err(removing) = ports.outputs().remove(&path).await {
            laravel::report(removing);
        }

        return Err(error);
    }

    Ok(())
}

/// The table as a CSV file; text that a spreadsheet would run as a formula is made safe.
fn file_of(table: &Table) -> laravel::Result<Vec<u8>> {
    let cell = |value: &Value| match value {
        Value::Null => String::new(),
        Value::Bool(true) => "ya".to_owned(),
        Value::Bool(false) => "tidak".to_owned(),
        Value::Int(number) | Value::Money(number) => number.to_string(),
        Value::Text(text) => safe_cell(text),
        Value::Date(day) => day.to_string(),
    };
    let mut lines: Vec<Vec<String>> = vec![table.columns.iter().map(|name| safe_cell(name)).collect()];
    lines.extend(table.rows.iter().map(|row| row.iter().map(cell).collect()));

    csv_bytes(&lines)
}

/// A run of the report that is the person's own. Someone else's, and another tenant's, are not there.
pub async fn show(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    report_id: &str,
    run_id: &str,
) -> laravel::Result<Result<Run, RunRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(report) = ports.definitions().find(scope, report_id).await? else {
        return Ok(Err(RunRefusal::NotFound));
    };
    let run = ports.runs().find(scope, report.definition.id, run_id).await?;

    Ok(run
        .filter(|run| run.requested_by_sub == actor.sub)
        .ok_or(RunRefusal::NotFound))
}

/// How many of the person's runs of one report are listed.
pub const HISTORY: u32 = 20;

/// The runs of a report that the person asked for, the newest first. A report they may not open has
/// none to list.
pub async fn history(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    report_id: &str,
) -> laravel::Result<Result<Vec<Run>, RunRefusal>> {
    let Ok(report) = manage_reports::open(ports, tenant, actor, report_id).await? else {
        return Ok(Err(RunRefusal::NotFound));
    };
    let runs = ports
        .runs()
        .of_asker(TenantScope::of(tenant), report.definition.id, &actor.sub, HISTORY)
        .await?;

    Ok(Ok(runs))
}

/// A run that is the person's own, with the report at the version it ran. Someone else's, and another
/// tenant's, are not there.
pub async fn open(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    run_id: &str,
) -> laravel::Result<Result<(Run, Report), RunRefusal>> {
    let scope = TenantScope::of(tenant);
    let found = ports.runs().by_public_id(scope, run_id).await?;
    let Some(run) = found.filter(|run| run.requested_by_sub == actor.sub) else {
        return Ok(Err(RunRefusal::NotFound));
    };
    let report = ports
        .definitions()
        .find_by_definition(scope, run.definition_id, run.report_version)
        .await?;

    Ok(report.map(|report| (run, report)).ok_or(RunRefusal::NotFound))
}

/// Gives up the runs whose job is gone: queued or running, and not moved for `STUCK_AFTER_MINUTES`. Run it
/// as often as you like; what it gives up it writes down as failed, with a line in the trail.
pub async fn sweep_stuck(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<u64> {
    let scope = TenantScope::of(tenant);
    let before = laravel::now().timestamp() - STUCK_AFTER_MINUTES.minutes();
    let mut swept = 0;

    for stale in ports.runs().stale(scope, before).await? {
        let actor = ports.accounts().user(&stale.requested_by_sub).await?;
        // Held, and looked at again: a job that took it up in the meantime keeps it.
        let given_up = laravel::db::transaction(async |_| {
            let Some(run) = ports.runs().hold_stale(scope, stale.id, before).await? else {
                return Ok(false);
            };
            let report = ports
                .definitions()
                .find_by_definition(scope, run.definition_id, run.report_version)
                .await?;
            let report_id = report.map(|report| report.definition.public_id).unwrap_or_default();
            conclude(
                ports,
                tenant,
                actor.as_ref(),
                &run,
                &report_id,
                failed(&RunRefusal::TimedOut, None),
            )
            .await?;

            Ok(true)
        })
        .await?;
        if given_up {
            tracing::warn!(run = %stale.public_id, "a run that did not move was given up");
            swept += 1;
        }
    }

    Ok(swept)
}

/// Removes the files whose time is up, and marks their runs expired. The runs stay, and so does what
/// the trail says of them. Run it as often as you like.
pub async fn purge_outputs(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<u64> {
    let scope = TenantScope::of(tenant);
    let mut purged = 0;
    for run in ports.runs().due_for_purge(scope, laravel::now().timestamp()).await? {
        if let Some(path) = &run.output_file
            && let Err(error) = ports.outputs().remove(path).await
        {
            // It is tried again tomorrow; the run still says there is a file.
            laravel::report(error);
            continue;
        }
        ports.runs().expire(scope, run.id).await?;
        purged += 1;
    }

    Ok(purged)
}
