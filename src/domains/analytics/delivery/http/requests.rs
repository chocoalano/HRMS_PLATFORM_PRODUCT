//! What each request may carry, and who may send it. They carry exactly what a report is made of and
//! nothing else: a body that names a tenant, a branch or any field these types do not have is
//! refused whole, so the scope of what a report reads is never the client's to say.

use laravel::prelude::*;
use laravel::validation::ValidatesRequest;

use crate::domains::analytics::application::commands::Ruling;
use crate::domains::analytics::domain::anomaly::Thresholds;
use crate::domains::analytics::domain::export::ExportFormat;
use crate::domains::analytics::domain::governance::{CorrectionKind, HoldScope};
use crate::domains::analytics::domain::report::{ReportSpec, Visibility};
use crate::domains::analytics::domain::run::RunParams;
use crate::domains::analytics::domain::settings::{AccessWatch, WorkingHours};
use crate::domains::analytics::domain::taxonomy::{Category, Object, object_of};
use crate::domains::analytics::domain::trail::TrailFilter;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;
use crate::shared::tenancy::zone;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// A report to save: a new one, or the next version of the one the path names.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct SaveReportForm {
    /// The workspace the form was opened in; it is checked against the session, never chosen from.
    pub tenant: Option<String>,
    #[validate(
        required.message("Isi nama laporan."),
        max_length(120).message("Nama laporan paling banyak :max karakter."),
        label = "Nama"
    )]
    pub name: String,
    /// What the report is made of. A validated struct cannot hold the enums a filter is made of, so
    /// it arrives as JSON and `spec()` reads it into the domain's types, which refuse a field of
    /// theirs that is not named, at every depth.
    #[validate(required.message("Susun laporannya dulu."))]
    pub spec: serde_json::Value,
}

impl SaveReportForm {
    pub fn spec(&self) -> Result<ReportSpec, serde_json::Error> {
        serde_json::from_value(self.spec.clone())
    }
}

impl ValidatesRequest for SaveReportForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_VIEW).await
    }
}

/// Shares a report, or takes it back.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ShareReportForm {
    pub tenant: Option<String>,
    #[validate(required, one_of("private", "shared"))]
    pub visibility: String,
}

impl ShareReportForm {
    pub fn visibility(&self) -> Option<Visibility> {
        Visibility::parse(&self.visibility)
    }
}

impl ValidatesRequest for ShareReportForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_VIEW).await
    }
}

/// A button that sends nothing but the workspace it was pressed in.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ReportAction {
    pub tenant: Option<String>,
}

impl ValidatesRequest for ReportAction {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_VIEW).await
    }
}

/// Asks for a run of a report. It carries what only narrows the run: the days to read and filters.
/// Whose view it reads through is not in it, and a body that says anything else is refused whole.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct RunReportForm {
    /// A version of the report; the latest when none.
    pub version: Option<u32>,
    /// `{"from": "2026-12-01", "to": "2026-12-31"}`; this month so far when none. Read into the
    /// domain's types by `params()`.
    pub period: Option<serde_json::Value>,
    /// Filters like the ones a report is saved with. Read into the domain's types by `params()`.
    pub filters: Option<serde_json::Value>,
    #[validate(max_length(200).message("Keperluan paling banyak :max karakter."), label = "Keperluan")]
    pub purpose: Option<String>,
}

/// What a run is given, read into the domain's types: the period and the filters, as they were sent.
fn run_params(
    period: &Option<serde_json::Value>,
    filters: &Option<serde_json::Value>,
) -> Result<RunParams, serde_json::Error> {
    serde_json::from_value(serde_json::json!({
        "period": period,
        "filters": filters.clone().unwrap_or_else(|| serde_json::json!([])),
    }))
}

impl RunReportForm {
    /// What the run is given, or what could not be read of it.
    pub fn params(&self) -> Result<RunParams, serde_json::Error> {
        run_params(&self.period, &self.filters)
    }

    /// What was asked, in words, for the fingerprint of the call.
    pub fn asked(&self) -> String {
        serde_json::json!({
            "version": self.version,
            "period": self.period,
            "filters": self.filters,
            "purpose": self.purpose,
        })
        .to_string()
    }
}

impl ValidatesRequest for RunReportForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_VIEW).await
    }
}

/// Asks, from a page, for a preview or a run of a report. What narrows it and nothing else: the page's
/// own `tenant` says which workspace it was opened in, and it is checked, never chosen from.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ReportRunForm {
    pub tenant: Option<String>,
    /// A version of the report; the latest when none.
    pub version: Option<u32>,
    /// `{"from": "2026-12-01", "to": "2026-12-31"}`; this month so far when none.
    pub period: Option<serde_json::Value>,
    /// Filters like the ones a report is saved with.
    pub filters: Option<serde_json::Value>,
    #[validate(max_length(200).message("Keperluan paling banyak :max karakter."), label = "Keperluan")]
    pub purpose: Option<String>,
}

impl ReportRunForm {
    /// What the run is given, or what could not be read of it.
    pub fn params(&self) -> Result<RunParams, serde_json::Error> {
        run_params(&self.period, &self.filters)
    }
}

impl ValidatesRequest for ReportRunForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_VIEW).await
    }
}

/// Asks, from a page, for the file of a run.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ExportAskForm {
    pub tenant: Option<String>,
    /// `csv` when none.
    #[validate(one_of("csv", "xlsx", "pdf"))]
    pub format: Option<String>,
    #[validate(max_length(200).message("Keperluan paling banyak :max karakter."), label = "Keperluan")]
    pub purpose: Option<String>,
}

impl ExportAskForm {
    pub fn format(&self) -> Option<ExportFormat> {
        ExportFormat::parse(self.format.as_deref().unwrap_or("csv"))
    }
}

impl ValidatesRequest for ExportAskForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_VIEW).await
    }
}

/// What is decided, from a page, of a request for an export.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ExportRulingForm {
    pub tenant: Option<String>,
    #[validate(required, one_of("approve", "reject", "revoke"))]
    pub decision: String,
}

impl ExportRulingForm {
    pub fn ruling(&self) -> Option<Ruling> {
        match self.decision.as_str() {
            "approve" => Some(Ruling::Approve),
            "reject" => Some(Ruling::Reject),
            "revoke" => Some(Ruling::Revoke),
            _ => None,
        }
    }
}

impl ValidatesRequest for ExportRulingForm {
    /// Whoever may decide holds the right to export or to manage the trail; the use case asks the rest.
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let workspace = request.extension::<Workspace>().or_abort(500)?;
        let held = if workspace.can(permission::ANALYTICS_EXPORT).await? {
            permission::ANALYTICS_EXPORT
        } else {
            permission::AUDIT_MANAGE
        };

        Workspace::allows(request, held).await
    }
}

/// Asks for the file of a run. What the file is for, and in which format; nothing about whose view it
/// shows, which the run settled.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct RequestExportForm {
    /// `csv` when none.
    #[validate(one_of("csv", "xlsx", "pdf"))]
    pub format: Option<String>,
    #[validate(max_length(200).message("Keperluan paling banyak :max karakter."), label = "Keperluan")]
    pub purpose: Option<String>,
}

impl RequestExportForm {
    pub fn format(&self) -> Option<ExportFormat> {
        ExportFormat::parse(self.format.as_deref().unwrap_or("csv"))
    }

    pub fn asked(&self) -> String {
        serde_json::json!({ "format": self.format, "purpose": self.purpose }).to_string()
    }
}

impl ValidatesRequest for RequestExportForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_VIEW).await
    }
}

/// What is decided of a request for an export.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct DecideExportForm {
    #[validate(required, one_of("approve", "reject", "revoke"))]
    pub decision: String,
}

impl DecideExportForm {
    pub fn ruling(&self) -> Option<Ruling> {
        match self.decision.as_str() {
            "approve" => Some(Ruling::Approve),
            "reject" => Some(Ruling::Reject),
            "revoke" => Some(Ruling::Revoke),
            _ => None,
        }
    }
}

impl ValidatesRequest for DecideExportForm {
    /// Whoever may decide holds the right to export or to manage the trail; the use case asks the rest.
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let workspace = request.extension::<Workspace>().or_abort(500)?;
        laravel::abort_unless(
            workspace.can(permission::ANALYTICS_EXPORT).await? || workspace.can(permission::AUDIT_MANAGE).await?,
            403,
        )?;

        Ok(true)
    }
}

/// A note beside a row of the trail: what it is, and why.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct CorrectionForm {
    pub tenant: Option<String>,
    #[validate(required, one_of("annotation", "supersedes"))]
    pub kind: String,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl CorrectionForm {
    pub fn kind(&self) -> Option<CorrectionKind> {
        CorrectionKind::parse(&self.kind)
    }
}

impl ValidatesRequest for CorrectionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::AUDIT_MANAGE).await
    }
}

/// How long the rows of one kind are kept.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct RetentionForm {
    pub tenant: Option<String>,
    pub years: u32,
}

impl ValidatesRequest for RetentionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::AUDIT_MANAGE).await
    }
}

/// A legal hold: what it keeps, and why. Only the fields of the scope it names are read.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct HoldForm {
    pub tenant: Option<String>,
    #[validate(required, one_of("object", "actor", "period"))]
    pub scope: String,
    pub object_kind: Option<String>,
    pub object_id: Option<u64>,
    pub actor_sub: Option<String>,
    pub from: Option<String>,
    pub until: Option<String>,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl HoldForm {
    /// What the hold keeps, or `None` when the fields do not say.
    pub fn scope(&self) -> Option<HoldScope> {
        match self.scope.as_str() {
            "object" => Some(HoldScope::Object(Object {
                kind: self.object_kind.clone()?,
                id: self.object_id?,
            })),
            "actor" => Some(HoldScope::Actor(self.actor_sub.clone()?)),
            "period" => Some(HoldScope::Period {
                from: moment(self.from.as_deref()?, false)?,
                until: moment(self.until.as_deref()?, true)?,
            }),
            _ => None,
        }
    }
}

impl ValidatesRequest for HoldForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::AUDIT_MANAGE).await
    }
}

/// Why a hold is let go.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ReleaseForm {
    pub tenant: Option<String>,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for ReleaseForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::AUDIT_MANAGE).await
    }
}

/// A moment a person typed: a full timestamp, or a day, which is the company's day: its first moment
/// when it starts a period and its last when it ends one.
pub fn moment(text: &str, last: bool) -> Option<Timestamp> {
    let text = text.trim();
    if let Ok(at) = text.parse::<Timestamp>() {
        return Some(at);
    }
    let day: Date = text.parse().ok()?;
    let clock = if last {
        day.at(23, 59, 59, 999_999_999)
    } else {
        day.at(0, 0, 0, 0)
    };

    zone::zone().instant(clock).ok()
}

/// What the page of the trail is asked for. Never the tenant: the server knows it.
#[laravel::query]
pub struct TrailQuery {
    pub actor: Option<String>,
    pub action: Option<String>,
    pub category: Option<String>,
    /// `employee:7`.
    pub object: Option<String>,
    /// A day, or a timestamp.
    pub from: Option<String>,
    pub until: Option<String>,
    pub correlation_id: Option<String>,
    pub before: Option<u64>,
    pub limit: Option<u32>,
}

fn wanted(text: &Option<String>) -> Option<&str> {
    text.as_deref().map(str::trim).filter(|text| !text.is_empty())
}

impl TrailQuery {
    /// The filter, or `None` when something in it is not what it says it is.
    pub fn filter(&self) -> Option<TrailFilter> {
        let category = match wanted(&self.category) {
            Some(text) => Some(Category::parse(text)?),
            None => None,
        };
        let object = match wanted(&self.object) {
            Some(text) => Some(object_of(text)?),
            None => None,
        };
        let at = |text: &Option<String>, last: bool| match wanted(text) {
            Some(text) => moment(text, last).map(Some),
            None => Some(None),
        };

        Some(TrailFilter {
            by_sub: wanted(&self.actor).map(str::to_owned),
            action: wanted(&self.action).map(str::to_owned),
            category,
            object,
            from: at(&self.from, false)?,
            until: at(&self.until, true)?,
            correlation_id: wanted(&self.correlation_id).map(str::to_owned),
            before: self.before,
            limit: self.limit.unwrap_or_default(),
        })
    }

    /// What was asked, as the form of the filter shows it.
    pub fn echo(&self) -> serde_json::Value {
        let text = |value: &Option<String>| wanted(value).unwrap_or_default().to_owned();

        serde_json::json!({
            "actor": text(&self.actor),
            "action": text(&self.action),
            "category": text(&self.category),
            "object": text(&self.object),
            "from": text(&self.from),
            "until": text(&self.until),
            "correlation_id": text(&self.correlation_id),
        })
    }
}

/// What is asked of the findings: all of them, or those of one status.
#[laravel::query]
pub struct FindingQuery {
    pub status: Option<String>,
}

/// What is decided of a finding, with the note that says how it was dealt with.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct FindingForm {
    pub tenant: Option<String>,
    #[validate(required, one_of("acknowledge", "dismiss"))]
    pub decision: String,
    #[validate(
        required.message("Isi catatan penanganan."),
        max_length(500).message("Catatan paling banyak :max karakter."),
        label = "Catatan"
    )]
    pub note: String,
}

impl FindingForm {
    pub fn dismisses(&self) -> bool {
        self.decision == "dismiss"
    }
}

impl ValidatesRequest for FindingForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::AUDIT_MANAGE).await
    }
}

/// What the dashboard is asked for: which persona's cards, among those the reader is offered. It says
/// nothing of who is looking or how far: the server knows that.
#[laravel::query]
pub struct DashboardQuery {
    pub persona: Option<String>,
}

/// Certifies a metric at the version in force. Only the manager of analytics may.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct CertifyForm {
    pub tenant: Option<String>,
    #[validate(max_length(500).message("Catatan validasi paling banyak :max karakter."), label = "Catatan validasi")]
    pub validation_note: Option<String>,
}

impl ValidatesRequest for CertifyForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_MANAGE).await
    }
}

/// Names who answers for a metric.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct OwnerForm {
    pub tenant: Option<String>,
    #[validate(required.message("Pilih pemilik metrik."), label = "Pemilik")]
    pub owner: String,
}

impl ValidatesRequest for OwnerForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ANALYTICS_MANAGE).await
    }
}

/// What a tenant sets about watching access: the numbers of the rules and the working day of an export.
/// Every field is sent, so that what is saved is what the page showed; the bounds are the domain's
/// and are said here beside each field as well.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct WatchForm {
    pub tenant: Option<String>,
    #[validate(
        between(10, 200).message("Isi angka bulat antara 10 dan 200."),
        label = "Baris akses atau ekspor"
    )]
    pub burst_accesses: i32,
    #[validate(between(1, 60).message("Isi angka bulat antara 1 dan 60."), label = "Menit")]
    pub burst_minutes: i32,
    #[validate(between(10, 500).message("Isi angka bulat antara 10 dan 500."), label = "Karyawan berbeda")]
    pub distinct_employees: i32,
    #[validate(between(2, 20).message("Isi angka bulat antara 2 dan 20."), label = "Penolakan")]
    pub refusals: i32,
    #[validate(between(0, 23).message("Isi angka bulat antara 0 dan 23."), label = "Jam mulai")]
    pub hours_from: i32,
    #[validate(between(1, 24).message("Isi angka bulat antara 1 dan 24."), label = "Jam selesai")]
    pub hours_until: i32,
    pub weekend_rest: bool,
}

impl WatchForm {
    /// What the form says, for the use case to judge once more.
    pub fn watch(&self) -> AccessWatch {
        let number = |value: i32| u32::try_from(value).unwrap_or(0);
        let hour = |value: i32| u8::try_from(value).unwrap_or(u8::MAX);

        AccessWatch {
            thresholds: Thresholds {
                burst_accesses: number(self.burst_accesses),
                burst_minutes: number(self.burst_minutes),
                distinct_employees: number(self.distinct_employees),
                refusals: number(self.refusals),
            },
            hours: WorkingHours {
                from: hour(self.hours_from),
                until: hour(self.hours_until),
                weekend_rest: self.weekend_rest,
            },
        }
    }
}

impl ValidatesRequest for WatchForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ANALYTICS_MANAGE).await
    }
}
