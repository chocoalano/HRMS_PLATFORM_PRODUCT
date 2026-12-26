//! Exporting the file of a run: asked for by the one who ran it, agreed to by another where the class
//! of the report says so, and taken once. Whoever decides, and whoever takes, is judged as the server
//! knows them now; what the caller says of them is not asked.

use laravel::time::ToSpan;
use serde_json::{Value, json};

use crate::domains::analytics::application::commands::{DecideExport, RequestExport, Ruling, TakeExport};
use crate::domains::analytics::application::ports::{Accounts, Holders, Journal, Outputs, Ports, Team};
use crate::domains::analytics::domain::dataset::ROW_LIMIT;
use crate::domains::analytics::domain::export::{
    ExportFormat, ExportRefusal, Grant, GrantState, HOURS_TO_DOWNLOAD, Holds, NewGrant, Verdict, class_name, gate,
};
use crate::domains::analytics::domain::fields::Classification;
use crate::domains::analytics::domain::report::{Report, class_of};
use crate::domains::analytics::domain::repositories::{
    AuditReader, GrantRepository, ReportRepository, RunRepository, SettingsRepository,
};
use crate::domains::analytics::domain::run::{PURPOSE_LENGTH, Run, RunKind, RunStatus};
use crate::domains::analytics::domain::{AuditAction, AuditEntry};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::files::watermark::{self, Mark};
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// What a download gives: the file, as it is to be sent, and the grant it was taken on.
#[derive(Clone, Debug)]
pub struct Taken {
    pub bytes: Vec<u8>,
    pub format: ExportFormat,
    pub grant: Grant,
}

type Outcome<T> = laravel::Result<Result<T, ExportRefusal>>;

/// Where the bell sends those who may agree to a request, and those who watch the trail.
const WAITING_PAGE: &str = "/analytics/approvals";
const LOG_PAGE: &str = "/audit/exports";

fn subject(grant: &Grant) -> String {
    format!("analytics_export:{}", grant.id)
}

/// Where a grant waits for those who may agree to it.
fn waiting_key(grant: &Grant) -> String {
    format!("report-export:{}", grant.id)
}

/// One step of a grant in the trail: which, of which run, how sensitive, and `more` of that step. Never
/// a row of the report, and never the mark that is printed on the file.
fn trail(action: AuditAction, grant: &Grant, run: &Run, report_id: &str, more: Value) -> AuditEntry {
    let mut meta = json!({
        "export": grant.id,
        "run_id": run.public_id,
        "report": report_id,
        "class": class_name(grant.class),
    });
    if let (Some(meta), Some(more)) = (meta.as_object_mut(), more.as_object()) {
        meta.extend(more.clone());
    }

    AuditEntry {
        action,
        subject: subject(grant),
        meta,
    }
}

async fn holds(ports: &impl Ports, tenant: &Tenant, sub: &str, wanted: &str) -> laravel::Result<bool> {
    Ok(ports
        .holders()
        .holding(tenant, wanted)
        .await?
        .iter()
        .any(|holder| holder == sub))
}

fn permission_of(needed: Holds) -> &'static str {
    match needed {
        Holds::View => permission::ANALYTICS_VIEW,
        Holds::Export => permission::ANALYTICS_EXPORT,
    }
}

/// Those who may agree to what `except_sub` asks: whoever holds both the trust with people's money and
/// the right to export, but the asker.
async fn approvers(ports: &impl Ports, tenant: &Tenant, except_sub: &str) -> laravel::Result<Vec<String>> {
    let trusted = ports.holders().holding(tenant, permission::EMPLOYEES_SENSITIVE).await?;
    let exporters = ports.holders().holding(tenant, permission::ANALYTICS_EXPORT).await?;

    Ok(trusted
        .into_iter()
        .filter(|sub| sub != except_sub && exporters.contains(sub))
        .collect())
}

/// The report and run the asker has the file of: their own run of a report. Anyone else's, and another
/// tenant's, are not there.
async fn owned(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &User,
    report_id: &str,
    run_id: &str,
) -> laravel::Result<Option<(Report, Run)>> {
    let Some(report) = ports.definitions().find(scope, report_id).await? else {
        return Ok(None);
    };
    let run = ports.runs().find(scope, report.definition.id, run_id).await?;

    Ok(run
        .filter(|run| run.requested_by_sub == actor.sub)
        .map(|run| (report, run)))
}

/// The report and run a grant is about, as the address names them: both must be the grant's own.
async fn named(
    ports: &impl Ports,
    scope: TenantScope,
    grant: &Grant,
    report_id: &str,
    run_id: &str,
) -> laravel::Result<Option<(Report, Run)>> {
    let Some(report) = ports.definitions().find(scope, report_id).await? else {
        return Ok(None);
    };
    let run = ports.runs().by_public_id(scope, run_id).await?;

    Ok(run
        .filter(|run| run.id == grant.run_id && run.definition_id == report.definition.id)
        .map(|run| (report, run)))
}

/// The public id of the report a run is of. The address of a run does not name its report, and the
/// use cases below ask for both; whose the run is, they still say.
pub async fn report_of(ports: &impl Ports, tenant: &Tenant, run_id: &str) -> laravel::Result<Option<String>> {
    let scope = TenantScope::of(tenant);
    let Some(run) = ports.runs().by_public_id(scope, run_id).await? else {
        return Ok(None);
    };
    let report = ports
        .definitions()
        .find_by_definition(scope, run.definition_id, run.report_version)
        .await?;

    Ok(report.map(|report| report.definition.public_id))
}

/// The grants of a run that is the person's own, the newest first.
pub async fn for_run(ports: &impl Ports, tenant: &Tenant, actor: &User, run_id: &str) -> laravel::Result<Vec<Grant>> {
    let scope = TenantScope::of(tenant);
    let found = ports.runs().by_public_id(scope, run_id).await?;
    let Some(run) = found.filter(|run| run.requested_by_sub == actor.sub) else {
        return Ok(Vec::new());
    };

    ports.grants().of_run(scope, run.id).await
}

/// What the person may decide about or take back, and nothing of what they may not.
#[derive(Clone, Debug)]
pub struct Desk {
    /// The requests that wait for this person to agree to them.
    pub awaiting: Vec<Waiting>,
    /// The grants that can still be taken and that this person may take back.
    pub standing: Vec<Waiting>,
}

/// The desk of whoever may decide about requests, or take back what was agreed to; `NotAllowed` for anyone
/// else. It asks nothing of `analytics.view`: deciding is for those who hold the trust and the right to
/// export, and keeping the trail is its own right.
pub async fn desk(ports: &impl Ports, tenant: &Tenant, actor: &User) -> Outcome<Desk> {
    let approves = holds(ports, tenant, &actor.sub, permission::EMPLOYEES_SENSITIVE).await?
        && holds(ports, tenant, &actor.sub, permission::ANALYTICS_EXPORT).await?;
    let keeps = holds(ports, tenant, &actor.sub, permission::AUDIT_MANAGE).await?;
    if !approves && !keeps {
        return Ok(Err(ExportRefusal::NotAllowed));
    }

    let scope = TenantScope::of(tenant);
    let awaiting = if approves {
        awaiting(ports, tenant, actor).await?
    } else {
        Vec::new()
    };
    // Whoever keeps the trail may take back any; the others, what they agreed to themselves.
    let standing: Vec<(Grant, String)> = ports
        .grants()
        .standing(scope, laravel::now().timestamp())
        .await?
        .into_iter()
        .filter(|(grant, _)| keeps || grant.decided_by_sub.as_deref() == Some(actor.sub.as_str()))
        .collect();

    Ok(Ok(Desk {
        awaiting,
        standing: with_askers(ports, scope, standing).await?,
    }))
}

/// The grants as lines of a list, each with the name of the one who asked.
async fn with_askers(
    ports: &impl Ports,
    scope: TenantScope,
    grants: Vec<(Grant, String)>,
) -> laravel::Result<Vec<Waiting>> {
    let askers: Vec<String> = grants.iter().map(|(grant, _)| grant.requested_by_sub.clone()).collect();
    let names = ports.trail().directory(scope, &askers, &[]).await?.accounts;

    Ok(grants
        .into_iter()
        .map(|(grant, run_id)| Waiting {
            asker: names.get(&grant.requested_by_sub).cloned(),
            grant,
            run_id,
        })
        .collect())
}

/// A request that waits for the person to agree to it.
#[derive(Clone, Debug)]
pub struct Waiting {
    pub grant: Grant,
    /// The public id of the run it is the file of.
    pub run_id: String,
    /// Who asked, by the name on their account; `None` once the account is gone.
    pub asker: Option<String>,
}

/// The requests waiting for a decision that the person may make: all of them but their own, and none
/// at all unless they hold both the trust and the right to export.
pub async fn awaiting(ports: &impl Ports, tenant: &Tenant, actor: &User) -> laravel::Result<Vec<Waiting>> {
    if !(holds(ports, tenant, &actor.sub, permission::EMPLOYEES_SENSITIVE).await?
        && holds(ports, tenant, &actor.sub, permission::ANALYTICS_EXPORT).await?)
    {
        return Ok(Vec::new());
    }
    let scope = TenantScope::of(tenant);
    let waiting: Vec<(Grant, String)> = ports
        .grants()
        .waiting(scope)
        .await?
        .into_iter()
        .filter(|(grant, _)| grant.requested_by_sub != actor.sub)
        .collect();

    with_askers(ports, scope, waiting).await
}

/// Writes down a request for the file of a run, and tells those who may agree to it.
pub async fn request(ports: &impl Ports, tenant: &Tenant, actor: &User, command: RequestExport) -> Outcome<Grant> {
    let scope = TenantScope::of(tenant);
    let Some((report, run)) = owned(ports, scope, actor, &command.report_id, &command.run_id).await? else {
        return Ok(Err(ExportRefusal::NotFound));
    };
    if run.kind != RunKind::Run || run.status != RunStatus::Succeeded || run.output_file.is_none() {
        return Ok(Err(ExportRefusal::NotReady));
    }
    if too_big(&run) {
        return Ok(Err(ExportRefusal::TooManyRows));
    }
    // The class is the one of the version that was run, worked out again from what the code allows now.
    let version = ports
        .definitions()
        .find_by_definition(scope, run.definition_id, run.report_version)
        .await?;
    let Some(class) = version.and_then(|report| class_of(&report.version.spec)) else {
        return Ok(Err(ExportRefusal::NotReady));
    };

    let settings = ports.settings().get(scope).await?;
    let rule = gate(class, settings.confidential_needs_approval);
    if !holds(ports, tenant, &actor.sub, permission_of(rule.holds)).await? {
        return Ok(Err(ExportRefusal::NotAllowed));
    }
    let purpose = command.purpose.as_deref().map(str::trim).unwrap_or_default();
    if purpose.chars().count() > PURPOSE_LENGTH {
        return Ok(Err(ExportRefusal::PurposeTooLong));
    }
    if rule.needs_purpose && purpose.is_empty() {
        return Ok(Err(ExportRefusal::PurposeRequired));
    }

    let now = laravel::now().timestamp();
    let new = NewGrant {
        run_id: run.id,
        requested_by_sub: actor.sub.clone(),
        purpose: purpose.to_owned(),
        format: command.format,
        class,
        verdict: if rule.needs_approval {
            Verdict::Pending
        } else {
            Verdict::Approved
        },
        decided_by_sub: None,
        expires_at: (!rule.needs_approval).then(|| now + HOURS_TO_DOWNLOAD.hours()),
        watermark: watermark::token(),
    };
    let report_id = report.definition.public_id.clone();

    let grant = laravel::db::transaction(async |_| {
        let grant = ports.grants().add(scope, new.clone()).await?;
        let more = json!({
            "format": grant.format.as_str(),
            "purpose": grant.purpose,
            "needs_approval": rule.needs_approval,
        });
        ports
            .journal()
            .audit(
                tenant,
                actor,
                trail(AuditAction::ReportExportRequested, &grant, &run, &report_id, more),
            )
            .await?;
        if rule.needs_approval {
            ask(ports, tenant, actor, &grant).await?;
        }

        Ok(grant)
    })
    .await?;

    Ok(Ok(grant))
}

/// Puts a request that waits in the bell of everyone who may agree to it, once each. With nobody who
/// may, whoever manages access is told.
async fn ask(ports: &impl Ports, tenant: &Tenant, asker: &User, grant: &Grant) -> laravel::Result<()> {
    let title = format!(
        "{} meminta ekspor laporan berkelas {}: {}",
        asker.name,
        class_name(grant.class),
        grant.purpose
    );
    let key = waiting_key(grant);
    let people = approvers(ports, tenant, &asker.sub).await?;
    for sub in &people {
        ports
            .team()
            .notify(tenant, sub, &key, &title, Some(WAITING_PAGE))
            .await?;
    }
    if people.is_empty() {
        ports.team().stuck(tenant, &key, &title).await?;
    }

    Ok(())
}

/// Approves, rejects or takes back a grant.
pub async fn decide(ports: &impl Ports, tenant: &Tenant, actor: &User, command: DecideExport) -> Outcome<Grant> {
    let scope = TenantScope::of(tenant);
    let Some(grant) = ports.grants().find(scope, command.export_id).await? else {
        return Ok(Err(ExportRefusal::NotFound));
    };
    let Some((report, run)) = named(ports, scope, &grant, &command.report_id, &command.run_id).await? else {
        return Ok(Err(ExportRefusal::NotFound));
    };
    let report_id = report.definition.public_id.clone();
    let now = laravel::now().timestamp();

    if command.ruling == Ruling::Revoke {
        // The one who agreed, or whoever keeps the trail, and only what is still good to take.
        let may = grant.decided_by_sub.as_deref() == Some(actor.sub.as_str())
            || holds(ports, tenant, &actor.sub, permission::AUDIT_MANAGE).await?;
        if !may {
            return Ok(Err(ExportRefusal::NotApprover));
        }
        if grant.state(now) != GrantState::Approved {
            return Ok(Err(ExportRefusal::NotRevocable));
        }

        return laravel::db::transaction(async |_| {
            if !ports.grants().revoke(scope, grant.id, now).await? {
                return Ok(Err(ExportRefusal::NotRevocable));
            }
            let entry = trail(AuditAction::ReportExportRevoked, &grant, &run, &report_id, json!({}));
            ports.journal().audit(tenant, actor, entry).await?;
            let key = format!("{}:revoked", waiting_key(&grant));
            let title = format!("Izin unduh ekspor laporan Anda dicabut oleh {}.", actor.name);
            ports
                .team()
                .notify(tenant, &grant.requested_by_sub, &key, &title, None)
                .await?;

            Ok(Ok(ports.grants().find(scope, grant.id).await?.unwrap_or(grant.clone())))
        })
        .await;
    }

    // Nobody agrees to what they asked for themselves, nor without both the trust and the right.
    if grant.requested_by_sub == actor.sub {
        return Ok(Err(ExportRefusal::OwnRequest));
    }
    if !(holds(ports, tenant, &actor.sub, permission::EMPLOYEES_SENSITIVE).await?
        && holds(ports, tenant, &actor.sub, permission::ANALYTICS_EXPORT).await?)
    {
        return Ok(Err(ExportRefusal::NotApprover));
    }
    if grant.verdict != Verdict::Pending {
        return Ok(Err(ExportRefusal::AlreadyDecided));
    }
    let (verdict, action, word) = match command.ruling {
        Ruling::Approve => (Verdict::Approved, AuditAction::ReportExportApproved, "disetujui"),
        _ => (Verdict::Rejected, AuditAction::ReportExportRejected, "ditolak"),
    };
    let expires = (verdict == Verdict::Approved).then(|| now + HOURS_TO_DOWNLOAD.hours());

    laravel::db::transaction(async |_| {
        if !ports
            .grants()
            .decide(scope, grant.id, &actor.sub, verdict, expires)
            .await?
        {
            return Ok(Err(ExportRefusal::AlreadyDecided));
        }
        ports
            .journal()
            .audit(tenant, actor, trail(action, &grant, &run, &report_id, json!({})))
            .await?;
        ports.team().settle(tenant, &waiting_key(&grant)).await?;
        let key = format!("{}:{word}", waiting_key(&grant));
        let title = format!("Permintaan ekspor laporan Anda {word} oleh {}.", actor.name);
        ports
            .team()
            .notify(tenant, &grant.requested_by_sub, &key, &title, None)
            .await?;

        Ok(Ok(ports.grants().find(scope, grant.id).await?.unwrap_or(grant.clone())))
    })
    .await
}

/// Writes down that a download was refused, and why; the one who watches is told of a second try.
async fn refuse(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    grant: &Grant,
    run: &Run,
    report_id: &str,
    refusal: ExportRefusal,
) -> laravel::Result<ExportRefusal> {
    let entry = trail(
        AuditAction::ReportExportRefused,
        grant,
        run,
        report_id,
        json!({ "reason": refusal.code() }),
    );
    laravel::db::transaction(async |_| ports.journal().audit(tenant, actor, entry.clone()).await).await?;

    if refusal == ExportRefusal::Spent && grant.class != Classification::Internal {
        let title = format!(
            "Unduhan kedua atas ekspor laporan {} ditolak: {} mencoba mengambil berkas yang sudah diunduh.",
            class_name(grant.class),
            actor.name
        );
        alert(ports, tenant, actor, grant, "second", &title).await;
    }

    Ok(refusal)
}

/// Tells those who read the trail. It is told after the fact and is not worth failing a download for.
async fn alert(ports: &impl Ports, tenant: &Tenant, actor: &User, grant: &Grant, reason: &str, title: &str) {
    let told = async {
        let key = format!("{}:alert-{reason}", waiting_key(grant));
        for sub in ports.holders().holding(tenant, permission::AUDIT_VIEW).await? {
            if sub != actor.sub {
                ports.team().notify(tenant, &sub, &key, title, Some(LOG_PAGE)).await?;
            }
        }

        ports
            .grants()
            .mark_alerted(TenantScope::of(tenant), grant.id, laravel::now().timestamp())
            .await
    };
    if let Err(error) = told.await {
        laravel::report(error);
    }
}

/// Whether the run says it holds more rows than an export may.
fn too_big(run: &Run) -> bool {
    run.row_count
        .is_some_and(|rows| usize::try_from(rows).unwrap_or(usize::MAX) > ROW_LIMIT)
}

/// The rows of the run's file, as the run made them, with the line of column names. `None` when there
/// are more rows than an export may hold: it stops reading at the first row over, and keeps none of them.
fn rows_of(bytes: &[u8]) -> Result<Option<Vec<Vec<String>>>, csv::Error> {
    let text = bytes.strip_prefix("\u{FEFF}".as_bytes()).unwrap_or(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(text);
    let mut rows = Vec::new();
    for record in reader.records() {
        // The first line names the columns: the limit is on what comes after it.
        if rows.len() > ROW_LIMIT {
            return Ok(None);
        }
        rows.push(record?.iter().map(str::to_owned).collect());
    }

    Ok(Some(rows))
}

fn made_into(format: ExportFormat, rows: &[Vec<String>], mark: &Mark) -> laravel::Result<Vec<u8>> {
    match format {
        ExportFormat::Csv => watermark::csv(rows, mark),
        ExportFormat::Xlsx => watermark::xlsx(rows, mark),
        ExportFormat::Pdf => Ok(watermark::pdf(rows, mark)),
    }
}

/// What a grant that is not good says why.
fn not_good(state: GrantState) -> Option<ExportRefusal> {
    match state {
        GrantState::Approved => None,
        GrantState::Pending => Some(ExportRefusal::NotApproved),
        GrantState::Rejected => Some(ExportRefusal::Rejected),
        GrantState::Revoked => Some(ExportRefusal::Revoked),
        GrantState::Expired => Some(ExportRefusal::Expired),
        GrantState::Spent => Some(ExportRefusal::Spent),
    }
}

/// The file of a grant that gives it, once, with the line in the trail that says so: no line, no file.
pub async fn take(ports: &impl Ports, tenant: &Tenant, actor: &User, command: TakeExport) -> Outcome<Taken> {
    let scope = TenantScope::of(tenant);
    let found = ports.grants().find(scope, command.export_id).await?;
    let Some(grant) = found.filter(|grant| grant.requested_by_sub == actor.sub) else {
        return Ok(Err(ExportRefusal::NotFound));
    };
    let Some((report, run)) = named(ports, scope, &grant, &command.report_id, &command.run_id).await? else {
        return Ok(Err(ExportRefusal::NotFound));
    };
    let report_id = report.definition.public_id.clone();
    let now = laravel::now().timestamp();
    let refused = async |refusal| refuse(ports, tenant, actor, &grant, &run, &report_id, refusal).await;

    if let Some(refusal) = not_good(grant.state(now)) {
        return Ok(Err(refused(refusal).await?));
    }
    // The grant is the asker's for as long as the asker may still ask.
    if ports.accounts().shut_out(tenant, &actor.sub).await? {
        return Ok(Err(refused(ExportRefusal::AccountVoid).await?));
    }
    let needed = permission_of(gate(grant.class, false).holds);
    if !holds(ports, tenant, &actor.sub, needed).await? {
        return Ok(Err(refused(ExportRefusal::PermissionLost).await?));
    }

    let Some(path) = run.output_file.clone().filter(|_| run.status == RunStatus::Succeeded) else {
        return Ok(Err(refused(ExportRefusal::FileGone).await?));
    };
    if too_big(&run) {
        return Ok(Err(refused(ExportRefusal::TooManyRows).await?));
    }
    // Only a file that is not there is gone; one that is there and cannot be read is a fault of the house.
    let bytes = match ports.outputs().read(&path).await {
        Ok(bytes) => bytes,
        Err(error) if error.is::<laravel::storage::NotFound>() => {
            return Ok(Err(refused(ExportRefusal::FileGone).await?));
        }
        Err(error) => return Err(error),
    };
    let Some(rows) = rows_of(&bytes).map_err(|error| laravel::Error::msg(error.to_string()))? else {
        return Ok(Err(refused(ExportRefusal::TooManyRows).await?));
    };
    let mark = Mark {
        name: actor.name.clone(),
        email: actor.email.clone(),
        at: tenancy::stamp(now),
        purpose: if grant.purpose.is_empty() {
            "-".to_owned()
        } else {
            grant.purpose.clone()
        },
        run_id: run.public_id.clone(),
        token: grant.watermark.clone(),
    };
    let bytes = made_into(grant.format, &rows, &mark)?;

    // Counted and written down together: if the line cannot be written, nothing was given.
    let more = json!({
        "format": grant.format.as_str(),
        "rows": run.row_count.unwrap_or(0),
        "purpose": grant.purpose,
    });
    let given = laravel::db::transaction(async |_| {
        if !ports.grants().claim_download(scope, grant.id, now).await? {
            return Ok(false);
        }
        let entry = trail(
            AuditAction::ReportExportDownloaded,
            &grant,
            &run,
            &report_id,
            more.clone(),
        );
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(true)
    })
    .await?;
    let latest = ports
        .grants()
        .find(scope, grant.id)
        .await?
        .unwrap_or_else(|| grant.clone());
    if !given {
        // Another took it between the look and the claim.
        let refusal = not_good(latest.state(now)).unwrap_or(ExportRefusal::Spent);

        return Ok(Err(refused(refusal).await?));
    }

    if grant.class == Classification::Sensitive {
        let title = format!("Ekspor laporan sensitif diunduh oleh {}.", actor.name);
        alert(ports, tenant, actor, &grant, "downloaded", &title).await;
    }
    let hours = ports.settings().watch(scope).await?.hours;
    if grant.class != Classification::Internal && hours.is_after(crate::shared::tenancy::zone::local(now)) {
        let title = format!(
            "Ekspor laporan {} diunduh di luar jam kerja oleh {}.",
            class_name(grant.class),
            actor.name
        );
        alert(ports, tenant, actor, &grant, "after-hours", &title).await;
    }

    Ok(Ok(Taken {
        bytes,
        format: grant.format,
        grant: latest,
    }))
}
