//! What the pages and the API receive.

use std::collections::HashMap;

use serde::Serialize;

use crate::domains::analytics::application::services::build_dashboard::{Board, Card, Detail, Group};
use crate::domains::analytics::application::services::export_reports::Waiting;
use crate::domains::analytics::application::services::manage_catalog::Entry;
use crate::domains::analytics::application::services::manage_reports::Offered;
use crate::domains::analytics::application::services::run_reports::Previewed;
use crate::domains::analytics::domain::anomaly::{Finding, PrivilegeReport, Route, Rule};
use crate::domains::analytics::domain::certification::{CertState, Standing};
use crate::domains::analytics::domain::dataset::{FieldKind, Period, Value};
use crate::domains::analytics::domain::export::{Grant, class_name};
use crate::domains::analytics::domain::export_log::{Entry as LogEntry, Log, Source as LogSource};
use crate::domains::analytics::domain::fields::Classification;
use crate::domains::analytics::domain::governance::{Correction, DisposableReport, Hold, HoldScope, Retention};
use crate::domains::analytics::domain::metrics::MetricDefinition;
use crate::domains::analytics::domain::report::{Report, ReportSpec, Visibility, class_of};
use crate::domains::analytics::domain::run::Run;
use crate::domains::analytics::domain::settings::AccessWatch;
use crate::domains::analytics::domain::taxonomy::{Category, category_of, known_actions, label_of};
use crate::domains::analytics::domain::trail::{Chain, Entry as TrailEntry, HopSource, Page, Subject};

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

/// The names on the accounts a page speaks of, by platform id. An account that is gone has none.
pub type Names = HashMap<String, String>;

const GONE: &str = "Akun yang sudah dihapus";

fn named(names: &Names, sub: &str) -> String {
    names.get(sub).cloned().unwrap_or_else(|| GONE.to_owned())
}

/// A row of the trail, as the reader may see it: what `mask` left of it. The platform's id of the actor
/// stays, because the filter by actor is made of it; the people who wrote notes are named, not numbered.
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
    pub fn of(entry: &TrailEntry, names: &Names) -> Self {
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
            corrections: entry
                .corrections
                .iter()
                .map(|note| CorrectionView::of(note, names))
                .collect(),
        }
    }
}

/// The accounts that wrote the notes beside these rows, whose names a page is to show.
pub fn writers_of(entries: &[TrailEntry]) -> Vec<String> {
    let mut subs: Vec<String> = entries
        .iter()
        .flat_map(|entry| entry.corrections.iter().map(|note| note.by_sub.clone()))
        .collect();
    subs.sort();
    subs.dedup();

    subs
}

#[derive(Debug, Serialize)]
pub struct PageView {
    pub entries: Vec<EntryView>,
    pub next: Option<u64>,
}

impl PageView {
    pub fn of(page: &Page, names: &Names) -> Self {
        Self {
            entries: page.entries.iter().map(|entry| EntryView::of(entry, names)).collect(),
            next: page.next,
        }
    }

    /// Nothing, for a filter that is not one.
    pub const fn nothing() -> Self {
        Self {
            entries: Vec::new(),
            next: None,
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
    pub fn of(chain: &Chain, names: &Names) -> Self {
        Self {
            correlation_id: chain.correlation_id.clone(),
            audit: chain.audit.iter().map(|entry| EntryView::of(entry, names)).collect(),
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

/// A note beside a row, with the name of who wrote it.
#[derive(Debug, Serialize)]
pub struct CorrectionView {
    pub id: u64,
    pub audit_event_id: u64,
    pub kind: &'static str,
    pub reason: String,
    pub by: String,
    pub at: String,
}

impl CorrectionView {
    pub fn of(note: &Correction, names: &Names) -> Self {
        Self {
            id: note.id,
            audit_event_id: note.audit_event_id,
            kind: note.kind.as_str(),
            reason: note.reason.clone(),
            by: named(names, &note.by_sub),
            at: note.at.to_string(),
        }
    }
}

/// A choice in a list: its value, and what it is called.
#[derive(Debug, Serialize)]
pub struct OptionView {
    pub value: &'static str,
    pub label: &'static str,
}

/// An action of the trail the filter may name, with the category it belongs to.
#[derive(Debug, Serialize)]
pub struct ActionView {
    pub value: &'static str,
    pub label: &'static str,
    pub category: Option<&'static str>,
}

pub fn categories() -> Vec<OptionView> {
    Category::ALL
        .iter()
        .map(|category| OptionView {
            value: category.as_str(),
            label: category.label(),
        })
        .collect()
}

/// Every action the taxonomy knows, by its label.
pub fn actions() -> Vec<ActionView> {
    let mut known: Vec<ActionView> = known_actions()
        .into_iter()
        .filter_map(|action| {
            Some(ActionView {
                value: action,
                label: label_of(action)?,
                category: category_of(action).map(|category| category.as_str()),
            })
        })
        .collect();
    known.sort_by_key(|action| action.label);

    known
}

/// A finding of unusual access, with the name of the person it is about and of who dealt with it.
#[derive(Debug, Serialize)]
pub struct FindingView {
    pub id: String,
    pub rule: &'static str,
    pub rule_label: &'static str,
    pub actor: ActorView,
    pub window_start: String,
    pub window_end: String,
    pub count: u32,
    pub severity: &'static str,
    /// How many rows of the trail it rests on; the rows are read in the trail.
    pub evidence: usize,
    pub status: &'static str,
    pub handled_by: Option<String>,
    pub handled_at: Option<String>,
    pub note: Option<String>,
    pub detected_at: String,
}

impl FindingView {
    pub fn of(finding: &Finding, names: &Names) -> Self {
        Self {
            id: finding.public_id.clone(),
            rule: finding.rule.as_str(),
            rule_label: finding.rule.label(),
            actor: ActorView {
                sub: finding.actor_sub.clone(),
                name: names.get(&finding.actor_sub).cloned(),
            },
            window_start: finding.window_start.to_string(),
            window_end: finding.window_end.to_string(),
            count: finding.count,
            severity: finding.severity.as_str(),
            evidence: finding.evidence.len(),
            status: finding.status.as_str(),
            handled_by: finding.handled_by_sub.as_ref().map(|sub| named(names, sub)),
            handled_at: finding.handled_at.map(|at| at.to_string()),
            note: finding.note.clone(),
            detected_at: finding.detected_at.to_string(),
        }
    }
}

/// The accounts whose names a list of findings shows.
pub fn people_of(findings: &[Finding]) -> Vec<String> {
    let mut subs: Vec<String> = findings
        .iter()
        .flat_map(|finding| [Some(finding.actor_sub.clone()), finding.handled_by_sub.clone()])
        .flatten()
        .collect();
    subs.sort();
    subs.dedup();

    subs
}

/// A rule the watch applies, in words, with the numbers this tenant uses.
#[derive(Debug, Serialize)]
pub struct RuleTextView {
    pub value: &'static str,
    pub label: &'static str,
    pub text: String,
}

pub fn rule_texts(watch: &AccessWatch) -> Vec<RuleTextView> {
    let limits = &watch.thresholds;
    let hours = &watch.hours;
    Rule::ALL
        .iter()
        .map(|rule| RuleTextView {
            value: rule.as_str(),
            label: rule.label(),
            text: match rule {
                Rule::Burst => format!(
                    "Satu orang membuat {} baris akses atau ekspor atau lebih dalam {} menit.",
                    limits.burst_accesses, limits.burst_minutes
                ),
                Rule::Scope => format!(
                    "Satu orang membuka {} karyawan berbeda atau lebih dalam satu hari.",
                    limits.distinct_employees
                ),
                Rule::AfterHours => format!(
                    "Ekspor data sensitif di luar jam kerja zona waktu organisasi ({:02}:00 sampai {:02}:00{}).",
                    hours.from,
                    hours.until,
                    if hours.weekend_rest {
                        ", Sabtu dan Minggu di luar jam kerja"
                    } else {
                        ""
                    }
                ),
                Rule::FirstExport => "Ekspor pertama yang pernah dilakukan seseorang.".to_owned(),
                Rule::ShutOut => {
                    "Akses oleh akun yang sudah ditangguhkan atau karyawan yang sudah berhenti.".to_owned()
                }
                Rule::Refusals => format!(
                    "{} penolakan ekspor atau akses atau lebih dalam satu jam.",
                    limits.refusals
                ),
                Rule::GrantThenExport => {
                    "Izin audit, data sensitif, atau ekspor baru diberikan, lalu penerimanya mengekspor dalam 24 jam."
                        .to_owned()
                }
            },
        })
        .collect()
}

/// Who holds each sensitive permission, by name, and how. No account number leaves with it.
#[derive(Debug, Serialize)]
pub struct PrivilegeView {
    pub lines: Vec<PermissionLineView>,
    pub as_of: String,
}

#[derive(Debug, Serialize)]
pub struct PermissionLineView {
    pub permission: String,
    pub holders: Vec<HolderView>,
}

#[derive(Debug, Serialize)]
pub struct HolderView {
    pub name: String,
    pub routes: Vec<RouteView>,
}

#[derive(Debug, Serialize)]
pub struct RouteView {
    pub kind: &'static str,
    pub role: Option<String>,
    pub since: Option<String>,
}

impl PrivilegeView {
    pub fn of(report: &PrivilegeReport) -> Self {
        Self {
            lines: report
                .lines
                .iter()
                .map(|line| PermissionLineView {
                    permission: line.permission.clone(),
                    holders: line
                        .holders
                        .iter()
                        .map(|holder| HolderView {
                            name: holder.name.clone(),
                            routes: holder
                                .routes
                                .iter()
                                .map(|held| RouteView {
                                    kind: match held.route {
                                        Route::Role(_) => "role",
                                        Route::Direct => "direct",
                                        Route::Platform => "platform",
                                    },
                                    role: match &held.route {
                                        Route::Role(name) => Some(name.clone()),
                                        _ => None,
                                    },
                                    since: held.since.map(|at| at.to_string()),
                                })
                                .collect(),
                        })
                        .collect(),
                })
                .collect(),
            as_of: report.as_of.to_string(),
        }
    }
}

/// How long one category of the trail is kept, or that nobody has said.
#[derive(Debug, Serialize)]
pub struct RuleView {
    pub category: &'static str,
    pub label: &'static str,
    pub years: Option<u32>,
    pub set_by: Option<String>,
    pub updated_at: Option<String>,
}

impl RuleView {
    /// Every category, with its rule when it has one.
    pub fn all(rules: &[Retention], names: &Names) -> Vec<Self> {
        Category::ALL
            .iter()
            .map(|category| {
                let rule = rules.iter().find(|rule| rule.category == *category);

                Self {
                    category: category.as_str(),
                    label: category.label(),
                    years: rule.map(|rule| rule.years),
                    set_by: rule.map(|rule| named(names, &rule.set_by_sub)),
                    updated_at: rule.map(|rule| rule.updated_at.to_string()),
                }
            })
            .collect()
    }
}

#[derive(Debug, Serialize)]
pub struct HoldView {
    pub id: u64,
    pub scope: serde_json::Value,
    pub reason: String,
    pub placed_by: String,
    pub placed_at: String,
    pub released: Option<serde_json::Value>,
}

impl HoldView {
    pub fn of(hold: &Hold, names: &Names) -> Self {
        let scope = match &hold.scope {
            HoldScope::Object(object) => {
                serde_json::json!({ "kind": "object", "object": format!("{}:{}", object.kind, object.id) })
            }
            HoldScope::Actor(sub) => {
                let shown = names.get(sub).cloned().unwrap_or_else(|| sub.clone());
                serde_json::json!({ "kind": "actor", "actor": shown })
            }
            HoldScope::Period { from, until } => {
                serde_json::json!({ "kind": "period", "from": from.to_string(), "until": until.to_string() })
            }
        };

        Self {
            id: hold.id,
            scope,
            reason: hold.reason.clone(),
            placed_by: named(names, &hold.placed_by_sub),
            placed_at: hold.placed_at.to_string(),
            released: hold.released.as_ref().map(|release| {
                serde_json::json!({
                    "by": named(names, &release.by_sub),
                    "at": release.at.to_string(),
                    "reason": release.reason,
                })
            }),
        }
    }
}

/// The accounts whose names the rules and holds show, or are about.
pub fn keepers_of(rules: &[Retention], holds: &[Hold]) -> Vec<String> {
    let mut subs: Vec<String> = rules.iter().map(|rule| rule.set_by_sub.clone()).collect();
    for hold in holds {
        subs.push(hold.placed_by_sub.clone());
        subs.extend(hold.released.iter().map(|release| release.by_sub.clone()));
        if let HoldScope::Actor(sub) = &hold.scope {
            subs.push(sub.clone());
        }
    }
    subs.sort();
    subs.dedup();

    subs
}

#[derive(Debug, Serialize)]
pub struct DisposableView {
    pub months: Vec<serde_json::Value>,
    pub total: u64,
    pub as_of: String,
}

impl DisposableView {
    pub fn of(report: &DisposableReport) -> Self {
        Self {
            months: report
                .months
                .iter()
                .map(|line| {
                    serde_json::json!({
                        "category": line.category.as_str(),
                        "label": line.category.label(),
                        "month": line.month,
                        "count": line.count,
                    })
                })
                .collect(),
            total: report.total,
            as_of: report.as_of.to_string(),
        }
    }
}

/// What the builder may offer: a dataset and the fields of its allowlist, each with its kind and how
/// sensitive it is. Nothing of the dataset's other fields.
#[derive(Debug, Serialize)]
pub struct OfferView {
    pub key: &'static str,
    pub fields: Vec<FieldView>,
}

#[derive(Debug, Serialize)]
pub struct FieldView {
    pub name: &'static str,
    pub kind: &'static str,
    pub class: Classification,
}

/// How far the reader's view reaches, so that a filter outside it can be told so.
#[derive(Debug, Serialize)]
pub struct ReachView {
    pub audience: crate::domains::analytics::domain::audience::Audience,
    pub branches: Vec<u64>,
}

const fn kind_name(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Bool => "bool",
        FieldKind::Int => "int",
        FieldKind::Money => "money",
        FieldKind::Text => "text",
        FieldKind::Date => "date",
    }
}

impl OfferView {
    pub fn of(offered: &Offered) -> Vec<Self> {
        offered
            .datasets
            .iter()
            .map(|offer| Self {
                key: offer.key,
                fields: offer
                    .fields
                    .iter()
                    .map(|field| FieldView {
                        name: field.name,
                        kind: kind_name(field.kind),
                        class: field.class,
                    })
                    .collect(),
            })
            .collect()
    }
}

impl ReachView {
    pub fn of(offered: &Offered) -> Self {
        Self {
            audience: offered.audience,
            branches: offered.branches.clone(),
        }
    }
}

fn cell(value: &Value) -> serde_json::Value {
    match value {
        Value::Null => serde_json::Value::Null,
        Value::Bool(flag) => serde_json::json!(flag),
        Value::Int(number) | Value::Money(number) => serde_json::json!(number),
        Value::Text(text) => serde_json::json!(text),
        Value::Date(day) => serde_json::json!(day.to_string()),
    }
}

/// The first rows of a report, as a page shows them once.
#[derive(Debug, Serialize)]
pub struct PreviewView {
    pub run_id: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<serde_json::Value>>,
    /// How many rows the whole report has.
    pub total: usize,
    pub effective_scope: Option<serde_json::Value>,
    pub certification: Option<String>,
}

impl PreviewView {
    pub fn of(previewed: &Previewed) -> Self {
        Self {
            run_id: previewed.run.public_id.clone(),
            columns: previewed.table.columns.clone(),
            rows: previewed
                .table
                .rows
                .iter()
                .map(|row| row.iter().map(cell).collect())
                .collect(),
            total: previewed.total,
            effective_scope: previewed.run.effective_scope.clone(),
            certification: previewed.run.certification.clone(),
        }
    }
}

/// A request that waits for the reader to agree to it. Who asked, what for and how sensitive; not
/// what the file holds.
#[derive(Debug, Serialize)]
pub struct AwaitingView {
    pub id: u64,
    pub run_id: String,
    pub asker: Option<String>,
    pub class: &'static str,
    pub format: &'static str,
    pub purpose: String,
    pub created_at: String,
}

impl AwaitingView {
    pub fn of(waiting: &Waiting) -> Self {
        Self {
            id: waiting.grant.id,
            run_id: waiting.run_id.clone(),
            asker: waiting.asker.clone(),
            class: class_name(waiting.grant.class),
            format: waiting.grant.format.as_str(),
            purpose: waiting.grant.purpose.clone(),
            created_at: waiting.grant.created_at.to_string(),
        }
    }
}

/// One line of the log of exports, with the names the accounts carry. The platform's ids stay with
/// the server.
#[derive(Debug, Serialize)]
pub struct LogLineView {
    pub at: String,
    pub source: &'static str,
    pub kind: &'static str,
    pub label: String,
    pub by: Option<String>,
    pub decided_by: Option<String>,
    pub purpose: Option<String>,
    pub run_id: Option<String>,
    pub rows: Option<u64>,
    pub decision: Option<String>,
    pub class: Option<String>,
    pub downloads: Option<u32>,
    pub revoked: bool,
    pub ungated: bool,
}

#[derive(Debug, Serialize)]
pub struct LogView {
    pub entries: Vec<LogLineView>,
    pub ungated: usize,
}

impl LogView {
    pub fn of(log: &Log, names: &HashMap<String, String>) -> Self {
        let named = |sub: &Option<String>| sub.as_ref().and_then(|sub| names.get(sub).cloned());
        let line = |entry: &LogEntry| LogLineView {
            at: entry.at.to_string(),
            source: match entry.source {
                LogSource::Request => "request",
                LogSource::Trail => "trail",
            },
            kind: entry.kind.as_str(),
            label: entry.label.clone(),
            by: named(&entry.by_sub),
            decided_by: named(&entry.decided_by_sub),
            purpose: entry.purpose.clone(),
            run_id: entry.run_id.clone(),
            rows: entry.rows,
            decision: entry.decision.clone(),
            class: entry.class.clone(),
            downloads: entry.downloads,
            revoked: entry.revoked,
            ungated: entry.ungated,
        };

        Self {
            entries: log.entries.iter().map(line).collect(),
            ungated: log.ungated,
        }
    }
}

/// The days a card is read over.
#[derive(Debug, Serialize)]
pub struct DaysView {
    pub from: String,
    pub to: String,
}

impl DaysView {
    fn of(period: Period) -> Self {
        Self {
            from: period.from.to_string(),
            to: period.to.to_string(),
        }
    }
}

/// Who the dashboard is for and over which days. The cards come after, as a deferred prop.
#[derive(Debug, Serialize)]
pub struct BoardView {
    pub persona: Option<&'static str>,
    pub offered: Vec<&'static str>,
    pub audience: crate::domains::analytics::domain::Audience,
    pub period: DaysView,
}

impl BoardView {
    pub fn of(board: &Board) -> Self {
        Self {
            persona: board.persona.map(|persona| persona.as_str()),
            offered: board.offered.iter().map(|persona| persona.as_str()).collect(),
            audience: board.audience,
            period: DaysView::of(board.period),
        }
    }
}

/// One metric opened: its cards, and how its people divide. No branch, department, or person is named by
/// an id, and a group of too few people has no number.
#[derive(Debug, Serialize)]
pub struct DetailView {
    pub card: Card,
    pub branches: Option<Vec<Group>>,
    pub departments: Option<Vec<Group>>,
}

impl DetailView {
    pub fn of(detail: Detail) -> Self {
        Self {
            card: detail.card,
            branches: detail.branches,
            departments: detail.departments,
        }
    }
}

/// A metric of the catalog as the tenant has it, and who answers for it.
#[derive(Debug, Serialize)]
pub struct CatalogRow {
    #[serde(flatten)]
    pub metric: &'static MetricDefinition,
    pub state: &'static str,
    pub standing: &'static str,
    /// The name of whoever answers for it; none until someone is named.
    pub owner: Option<String>,
    pub certified_version: Option<u32>,
    pub certified_by: Option<String>,
    pub certified_at: Option<String>,
    /// What it was checked against; only the manager of analytics is told.
    pub note: Option<String>,
}

impl CatalogRow {
    pub fn of(entry: &Entry, names: &HashMap<String, String>, manager: bool) -> Self {
        let kept = entry.certification.as_ref();
        let name = |sub: &Option<String>| {
            sub.as_ref().map(|sub| {
                names
                    .get(sub)
                    .cloned()
                    .unwrap_or_else(|| "Akun yang sudah dihapus".to_owned())
            })
        };

        Self {
            metric: entry.definition,
            state: match entry.state {
                CertState::Draft => "draft",
                CertState::Certified => "certified",
                CertState::Retired => "retired",
            },
            standing: match entry.standing {
                Standing::Official => "official",
                Standing::Unofficial => "unofficial",
                Standing::Hidden => "hidden",
            },
            owner: kept.and_then(|row| name(&row.owner_sub)),
            certified_version: kept.filter(|row| row.certified_at.is_some()).map(|row| row.version),
            certified_by: kept.and_then(|row| name(&row.certified_by_sub)),
            certified_at: kept.and_then(|row| row.certified_at).map(|at| at.to_string()),
            note: kept
                .filter(|row| manager && !row.validation_note.is_empty())
                .map(|row| row.validation_note.clone()),
        }
    }
}

/// Someone who may be named the owner of a metric.
#[derive(Debug, Serialize)]
pub struct OwnerChoice {
    pub value: String,
    pub label: String,
}

/// What a tenant has set about watching access, as the page shows and sends it back.
#[derive(Debug, Serialize)]
pub struct WatchView {
    pub burst_accesses: u32,
    pub burst_minutes: u32,
    pub distinct_employees: u32,
    pub refusals: u32,
    pub hours_from: u8,
    pub hours_until: u8,
    pub weekend_rest: bool,
}

impl WatchView {
    pub fn of(watch: &AccessWatch) -> Self {
        Self {
            burst_accesses: watch.thresholds.burst_accesses,
            burst_minutes: watch.thresholds.burst_minutes,
            distinct_employees: watch.thresholds.distinct_employees,
            refusals: watch.thresholds.refusals,
            hours_from: watch.hours.from,
            hours_until: watch.hours.until,
            weekend_rest: watch.hours.weekend_rest,
        }
    }
}

/// The least and the most each number may be, as the domain holds them.
pub fn watch_limits() -> serde_json::Value {
    use crate::domains::analytics::domain::anomaly::{BURST_LIMITS, EMPLOYEE_LIMITS, REFUSAL_LIMITS, WINDOW_LIMITS};
    use crate::domains::analytics::domain::settings::{FROM_LIMITS, UNTIL_LIMITS};

    serde_json::json!({
        "burst_accesses": [BURST_LIMITS.0, BURST_LIMITS.1],
        "burst_minutes": [WINDOW_LIMITS.0, WINDOW_LIMITS.1],
        "distinct_employees": [EMPLOYEE_LIMITS.0, EMPLOYEE_LIMITS.1],
        "refusals": [REFUSAL_LIMITS.0, REFUSAL_LIMITS.1],
        "hours_from": [FROM_LIMITS.0, FROM_LIMITS.1],
        "hours_until": [UNTIL_LIMITS.0, UNTIL_LIMITS.1],
    })
}
