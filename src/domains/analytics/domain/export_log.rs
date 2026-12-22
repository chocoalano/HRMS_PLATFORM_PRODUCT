//! The log of exports: every time a file with people's data was asked for or taken, from the requests
//! for the gated kinds of it (identity numbers, a report's file) and from the trail, whatever domain
//! it was taken in. Where a file with sensitive rows left without the gate, the log says so.

use laravel::time::Timestamp;
use serde_json::Value;

/// What the file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The file of identity numbers.
    Identity,
    /// The file of a custom report's run.
    Report,
    /// An export a domain makes on its own.
    Domain,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Report => "report",
            Self::Domain => "domain",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Identity, Self::Report, Self::Domain]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

/// Where a line of the log was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A request for an export, with what was decided about it.
    Request,
    /// The trail: a file that was taken.
    Trail,
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub at: Timestamp,
    pub source: Source,
    pub kind: Kind,
    /// What happened, in Indonesian.
    pub label: String,
    /// The trail's action, for a line read from it.
    pub action: Option<String>,
    pub by_sub: Option<String>,
    pub purpose: Option<String>,
    /// The public id of the run whose file it is.
    pub run_id: Option<String>,
    pub rows: Option<u64>,
    /// What the gate decided, for a request: `pending`, `approved` or `rejected`.
    pub decision: Option<String>,
    pub decided_by_sub: Option<String>,
    /// How sensitive the file of a report is.
    pub class: Option<String>,
    /// How many times a request's file was taken.
    pub downloads: Option<u32>,
    pub revoked: bool,
    pub subject: Option<String>,
    /// A file with sensitive rows that did not go through the gate.
    pub ungated: bool,
}

/// What is asked of the log. Never the tenant, and never a branch: the server knows those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub by_sub: Option<String>,
    pub from: Option<Timestamp>,
    pub until: Option<Timestamp>,
    pub limit: u32,
}

pub const DEFAULT_LIMIT: u32 = 100;
pub const MAX_LIMIT: u32 = 500;

impl Default for Query {
    fn default() -> Self {
        Self {
            by_sub: None,
            from: None,
            until: None,
            limit: DEFAULT_LIMIT,
        }
    }
}

impl Query {
    /// The most lines one answer holds: at least one, and never more than the cap.
    pub fn bounded(&self) -> u32 {
        self.limit.clamp(1, MAX_LIMIT)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Log {
    /// The newest first.
    pub entries: Vec<Entry>,
    /// How many of them left without the gate.
    pub ungated: usize,
}

/// A request for an export, as the table holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestRow {
    pub id: u64,
    pub kind: Kind,
    pub requested_by_sub: String,
    pub purpose: String,
    pub format: String,
    pub decision: String,
    pub decided_by_sub: Option<String>,
    pub run_id: Option<String>,
    pub class: Option<String>,
    pub downloads: u32,
    pub revoked: bool,
    pub created_at: Timestamp,
}

/// A row of the trail, as the log reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct TrailRow {
    pub id: u64,
    pub action: String,
    pub subject: Option<String>,
    pub actor_sub: Option<String>,
    pub purpose: Option<String>,
    pub meta: Value,
    pub created_at: Timestamp,
}

/// Why the log was not given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogRefusal {
    /// The log is read by those who watch the trail.
    NotAllowed,
}

impl LogRefusal {
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotAllowed => "Anda tidak punya akses ke log ekspor.",
        }
    }
}
