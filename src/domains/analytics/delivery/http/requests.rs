//! What each request may carry, and who may send it. They carry exactly what a report is made of and
//! nothing else: a body that names a tenant, a branch or any field these types do not have is
//! refused whole, so the scope of what a report reads is never the client's to say.

use laravel::prelude::*;
use laravel::validation::ValidatesRequest;

use crate::domains::analytics::application::commands::Ruling;
use crate::domains::analytics::domain::export::ExportFormat;
use crate::domains::analytics::domain::governance::{CorrectionKind, HoldScope};
use crate::domains::analytics::domain::report::{ReportSpec, Visibility};
use crate::domains::analytics::domain::run::RunParams;
use crate::domains::analytics::domain::taxonomy::Object;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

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

impl RunReportForm {
    /// What the run is given, or what could not be read of it.
    pub fn params(&self) -> Result<RunParams, serde_json::Error> {
        serde_json::from_value(serde_json::json!({
            "period": self.period,
            "filters": self.filters.clone().unwrap_or_else(|| serde_json::json!([])),
        }))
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
                from: self.from.as_deref()?.parse().ok()?,
                until: self.until.as_deref()?.parse().ok()?,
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
