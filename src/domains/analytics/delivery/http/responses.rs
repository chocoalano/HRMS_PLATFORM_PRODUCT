//! What the pages and the API receive.

use serde::Serialize;

use crate::domains::analytics::domain::export::Grant;
use crate::domains::analytics::domain::fields::Classification;
use crate::domains::analytics::domain::governance::{
    AuditRefusal, Correction, DisposableReport, Hold, HoldScope, Retention,
};
use crate::domains::analytics::domain::report::{Report, ReportSpec, Visibility, class_of};
use crate::domains::analytics::domain::run::Run;
use crate::domains::analytics::domain::trail::{Chain, Entry as TrailEntry, HopSource, Page, Subject, TrailRefusal};

/// A report as the person who asked sees it.
#[derive(Debug, Serialize)]
pub struct ReportView {
    pub id: String,
    pub name: String,
    pub visibility: Visibility,
    /// Whether it is the person's own; the owner's account is not told.
    pub mine: bool,
    pub archived: bool,
    pub version: u32,
    pub class: Option<Classification>,
    pub spec: ReportSpec,
}

impl ReportView {
    pub fn of(report: &Report, viewer_sub: &str) -> Self {
        Self {
            id: report.definition.public_id.clone(),
            name: report.definition.name.clone(),
            visibility: report.definition.visibility,
            mine: report.definition.owner_sub == viewer_sub,
            archived: report.definition.archived_at.is_some(),
            version: report.version.version,
            class: class_of(&report.version.spec),
            spec: report.version.spec.clone(),
        }
    }
}

/// A run as its asker reads it. The file is not named: it is fetched through the export gate, and a
/// path of the vault says nothing to anyone.
#[derive(Debug, Serialize)]
pub struct RunView {
    pub id: String,
    pub report_id: String,
    pub version: u32,
    pub kind: &'static str,
    pub status: &'static str,
    pub dataset: String,
    pub params: serde_json::Value,
    pub effective_scope: Option<serde_json::Value>,
    pub row_count: Option<u32>,
    pub as_of: Option<String>,
    pub lineage: Option<serde_json::Value>,
    pub certification: Option<String>,
    pub output_available: bool,
    pub output_expires_at: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

impl RunView {
    pub fn of(run: &Run, report_id: &str) -> Self {
        Self {
            id: run.public_id.clone(),
            report_id: report_id.to_owned(),
            version: run.report_version,
            kind: run.kind.as_str(),
            status: run.status.as_str(),
            dataset: run.dataset.clone(),
            params: serde_json::to_value(&run.params).unwrap_or_default(),
            effective_scope: run.effective_scope.clone(),
            row_count: run.row_count,
            as_of: run.as_of.map(|at| at.to_string()),
            lineage: run.lineage.clone(),
            certification: run.certification.clone(),
            output_available: run.output_file.is_some(),
            output_expires_at: run.output_expires_at.map(|at| at.to_string()),
            error: run.error.clone(),
            created_at: run.created_at.to_string(),
            finished_at: run.finished_at.map(|at| at.to_string()),
        }
    }
}

/// A request for an export as its asker, or the one who decides it, reads it. The mark printed on the
/// file stays with the server, and no row of the report is in it.
#[derive(Debug, Serialize)]
pub struct ExportView {
    pub id: u64,
    pub report_id: String,
    pub run_id: String,
    pub status: &'static str,
    pub class: Classification,
    pub format: &'static str,
    pub purpose: Option<String>,
    pub expires_at: Option<String>,
    pub downloads_left: u32,
    pub created_at: String,
}

impl ExportView {
    pub fn of(grant: &Grant, report_id: &str, run_id: &str, now: laravel::time::Timestamp) -> Self {
        Self {
            id: grant.id,
            report_id: report_id.to_owned(),
            run_id: run_id.to_owned(),
            status: grant.state(now).as_str(),
            class: grant.class,
            format: grant.format.as_str(),
            purpose: Some(grant.purpose.clone()).filter(|purpose| !purpose.is_empty()),
            expires_at: grant.expires_at.map(|at| at.to_string()),
            downloads_left: grant.max_downloads.saturating_sub(grant.download_count),
            created_at: grant.created_at.to_string(),
        }
    }
}

/// How a refusal to read the trail reaches an API client: the status and the code.
pub const fn trail_status(refusal: TrailRefusal) -> (u16, &'static str) {
    match refusal {
        TrailRefusal::NotAllowed => (403, "forbidden"),
    }
}

/// How a refusal of the keeping reaches an API client: what the person may not do is `403`, what is not
/// there is `404`, a hold already released is `409`, and the rest is a request to correct.
pub const fn audit_status(refusal: AuditRefusal) -> (u16, &'static str) {
    match refusal {
        AuditRefusal::NotAllowed => (403, "forbidden"),
        AuditRefusal::NotFound => (404, "not_found"),
        AuditRefusal::AlreadyReleased => (409, "already_released"),
        AuditRefusal::ReasonRequired
        | AuditRefusal::ReasonTooLong
        | AuditRefusal::RetentionTooShort
        | AuditRefusal::RetentionTooLong
        | AuditRefusal::BadScope => (422, "validation_failed"),
    }
}

/// A row of the trail, as the reader may see it: what `mask` left of it.
#[derive(Debug, Serialize)]
pub struct EntryView {
    pub id: u64,
    pub at: String,
    pub actor: Option<ActorView>,
    pub action: String,
    pub label: Option<String>,
    pub category: Option<&'static str>,
    pub sensitive: bool,
    pub subject: Option<SubjectView>,
    pub correlation_id: Option<String>,
    pub purpose: Option<String>,
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub corrections: Vec<CorrectionView>,
}

#[derive(Debug, Serialize)]
pub struct ActorView {
    pub sub: String,
    pub name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SubjectView {
    pub text: String,
    pub kind: Option<String>,
    pub id: Option<u64>,
    pub name: Option<String>,
}

impl SubjectView {
    fn of(subject: &Subject) -> Self {
        Self {
            text: subject.text.clone(),
            kind: subject.kind.clone(),
            id: subject.id,
            name: subject.name.clone(),
        }
    }
}

impl EntryView {
    pub fn of(entry: &TrailEntry) -> Self {
        Self {
            id: entry.id,
            at: entry.at.to_string(),
            actor: entry.actor.as_ref().map(|actor| ActorView {
                sub: actor.sub.clone(),
                name: actor.name.clone(),
            }),
            action: entry.action.clone(),
            label: entry.label.clone(),
            category: entry.category.map(|category| category.as_str()),
            sensitive: entry.sensitive,
            subject: entry.subject.as_ref().map(SubjectView::of),
            correlation_id: entry.correlation_id.clone(),
            purpose: entry.purpose.clone(),
            meta: entry.meta.clone(),
            before: entry.before.clone(),
            after: entry.after.clone(),
            corrections: entry.corrections.iter().map(CorrectionView::of).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PageView {
    pub entries: Vec<EntryView>,
    pub next: Option<u64>,
}

impl PageView {
    pub fn of(page: &Page) -> Self {
        Self {
            entries: page.entries.iter().map(EntryView::of).collect(),
            next: page.next,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HopView {
    pub source: &'static str,
    pub name: String,
    pub subject: SubjectView,
    pub at: String,
    pub state: String,
    pub attempts: u32,
}

#[derive(Debug, Serialize)]
pub struct ChainView {
    pub correlation_id: String,
    pub audit: Vec<EntryView>,
    pub hops: Vec<HopView>,
}

impl ChainView {
    pub fn of(chain: &Chain) -> Self {
        Self {
            correlation_id: chain.correlation_id.clone(),
            audit: chain.audit.iter().map(EntryView::of).collect(),
            hops: chain
                .hops
                .iter()
                .map(|hop| HopView {
                    source: match hop.source {
                        HopSource::Outbox => "outbox",
                        HopSource::Delivery => "delivery",
                    },
                    name: hop.name.clone(),
                    subject: SubjectView::of(&hop.subject),
                    at: hop.at.to_string(),
                    state: hop.state.clone(),
                    attempts: hop.attempts,
                })
                .collect(),
        }
    }
}

/// A note beside a row.
#[derive(Debug, Serialize)]
pub struct CorrectionView {
    pub id: u64,
    pub audit_event_id: u64,
    pub kind: &'static str,
    pub reason: String,
    pub by_sub: String,
    pub at: String,
}

impl CorrectionView {
    pub fn of(note: &Correction) -> Self {
        Self {
            id: note.id,
            audit_event_id: note.audit_event_id,
            kind: note.kind.as_str(),
            reason: note.reason.clone(),
            by_sub: note.by_sub.clone(),
            at: note.at.to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RuleView {
    pub category: &'static str,
    pub label: &'static str,
    pub years: u32,
    pub set_by_sub: String,
    pub updated_at: String,
}

impl RuleView {
    pub fn of(rule: &Retention) -> Self {
        Self {
            category: rule.category.as_str(),
            label: rule.category.label(),
            years: rule.years,
            set_by_sub: rule.set_by_sub.clone(),
            updated_at: rule.updated_at.to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HoldView {
    pub id: u64,
    pub scope: serde_json::Value,
    pub reason: String,
    pub placed_by_sub: String,
    pub placed_at: String,
    pub released: Option<serde_json::Value>,
}

impl HoldView {
    pub fn of(hold: &Hold) -> Self {
        let scope = match &hold.scope {
            HoldScope::Object(object) => {
                serde_json::json!({ "kind": "object", "object": format!("{}:{}", object.kind, object.id) })
            }
            HoldScope::Actor(sub) => serde_json::json!({ "kind": "actor", "actor": sub }),
            HoldScope::Period { from, until } => {
                serde_json::json!({ "kind": "period", "from": from.to_string(), "until": until.to_string() })
            }
        };

        Self {
            id: hold.id,
            scope,
            reason: hold.reason.clone(),
            placed_by_sub: hold.placed_by_sub.clone(),
            placed_at: hold.placed_at.to_string(),
            released: hold.released.as_ref().map(|release| {
                serde_json::json!({ "by_sub": release.by_sub, "at": release.at.to_string(), "reason": release.reason })
            }),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct DisposableView {
    pub rules: Vec<RuleView>,
    pub months: Vec<serde_json::Value>,
    pub total: u64,
    pub as_of: String,
}

impl DisposableView {
    pub fn of(report: &DisposableReport) -> Self {
        Self {
            rules: report.rules.iter().map(RuleView::of).collect(),
            months: report
                .months
                .iter()
                .map(|line| serde_json::json!({ "category": line.category.as_str(), "month": line.month, "count": line.count }))
                .collect(),
            total: report.total,
            as_of: report.as_of.to_string(),
        }
    }
}
