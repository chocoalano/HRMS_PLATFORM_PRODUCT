//! Matching what HRMS sent a subscriber with what the subscriber says it received, by event id, and
//! what a run of that records. Nothing here reads a database or a file.

use std::collections::BTreeSet;

use laravel::time::Timestamp;

/// The most event ids a list may hold, and the most events a window may cover.
pub const MAX_IDS: usize = 50_000;
/// The most bytes of a list that is read. 50,000 ids of 36 characters fit in two megabytes.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
/// How many bad rows a refusal names; it says how many there are in all.
pub const REPORTED_ROWS: usize = 100;
/// The page that reconciles the accounting hand-over of payroll. It belongs to `payroll` and is
/// only linked from here.
pub const PAYROLL_RECONCILIATION_PATH: &str = "/payroll/reconciliation";

/// The period events are looked at in: `from` up to but not including `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub from: Timestamp,
    pub to: Timestamp,
}

impl Window {
    /// `None` when the window ends where it starts or before.
    pub fn new(from: Timestamp, to: Timestamp) -> Option<Self> {
        (from < to).then_some(Self { from, to })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// What HRMS published against what it made to send.
    Internal,
    /// What HRMS sent a subscriber against the list the subscriber gave.
    List,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Internal => "internal",
            Self::List => "list",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Internal, Self::List]
            .into_iter()
            .find(|kind| kind.as_str() == value)
    }
}

/// Event ids as the two sides hold them, sorted, each once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Both sides have them.
    pub both: Vec<String>,
    /// HRMS sent them and the receiver does not have them.
    pub missing: Vec<String>,
    /// The receiver has them and HRMS has no such event in this window.
    pub unknown: Vec<String>,
    /// The receiver's list names them more than once.
    pub duplicates: Vec<String>,
}

/// An id as it is compared: without the spaces around it, in lower case.
pub fn normalize(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// What `published` and `received` have in common, and what only one of them has. Spaces and letter
/// case make no difference, and an id the receiver lists twice is one id that is also a duplicate.
pub fn compare(published: &[String], received: &[String]) -> Outcome {
    let published: BTreeSet<String> = published.iter().map(|id| normalize(id)).collect();
    let mut received_once = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for id in received.iter().map(|id| normalize(id)) {
        if !received_once.contains(&id) {
            received_once.insert(id);
        } else {
            duplicates.insert(id);
        }
    }

    Outcome {
        both: published.intersection(&received_once).cloned().collect(),
        missing: published.difference(&received_once).cloned().collect(),
        unknown: received_once.difference(&published).cloned().collect(),
        duplicates: duplicates.into_iter().collect(),
    }
}

/// One row of a list as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRow {
    /// As a spreadsheet counts them, so that the header is row 1.
    pub number: usize,
    pub cells: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NotUuid,
    /// More than the one column that holds the ids.
    ExtraColumns,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadRow {
    pub row: usize,
    pub problem: Problem,
}

/// Why a list was not taken. A list with one bad row is not taken at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListRefusal {
    /// The file could not be read; the words are the reader's.
    Unreadable(String),
    TooLarge,
    Empty,
    TooMany,
    Rows {
        total: usize,
        shown: Vec<BadRow>,
    },
}

/// The ids of a list, normalized and in the order of the file. The first row is a header unless it
/// is itself an id.
pub fn parse_ids(rows: &[ListRow]) -> Result<Vec<String>, ListRefusal> {
    let Some(first) = rows.first() else {
        return Err(ListRefusal::Empty);
    };
    let header = first.cells.first().is_none_or(|cell| !is_uuid(&normalize(cell)));
    let data = if header { &rows[1..] } else { rows };
    if data.is_empty() {
        return Err(ListRefusal::Empty);
    }
    if data.len() > MAX_IDS {
        return Err(ListRefusal::TooMany);
    }

    let mut ids = Vec::with_capacity(data.len());
    let mut shown = Vec::new();
    let mut total = 0;
    for row in data {
        let id = normalize(row.cells.first().map_or("", String::as_str));
        let problem = if !is_uuid(&id) {
            Some(Problem::NotUuid)
        } else if row.cells.iter().skip(1).any(|cell| !cell.trim().is_empty()) {
            Some(Problem::ExtraColumns)
        } else {
            None
        };
        match problem {
            Some(problem) => {
                total += 1;
                if shown.len() < REPORTED_ROWS {
                    shown.push(BadRow {
                        row: row.number,
                        problem,
                    });
                }
            }
            None => ids.push(id),
        }
    }
    if total > 0 {
        return Err(ListRefusal::Rows { total, shown });
    }

    Ok(ids)
}

/// A UUID in its plain form: 36 characters, hyphens after the 8th, 13th, 18th and 23rd.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| {
            if matches!(at, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// What a run found, to be written down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRun {
    pub kind: Kind,
    pub subscription_id: Option<u64>,
    pub window: Window,
    pub operator_sub: String,
    /// Events that should have reached the subscriber, or pairs of event and subscription for an
    /// internal run.
    pub published: u32,
    /// Rows of the receiver's list, duplicates included; none for an internal run.
    pub received: Option<u32>,
    pub matched: u32,
    pub missing: u32,
    pub unknown: u32,
    pub duplicates: u32,
    /// Deliveries an internal run found missing, and the ones it made.
    pub orphans: u32,
    pub recreated: u32,
    pub missing_ids: Vec<String>,
    pub unknown_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: u64,
    pub kind: Kind,
    pub subscription_id: Option<u64>,
    pub window: Window,
    pub operator_sub: String,
    pub published: u32,
    pub received: Option<u32>,
    pub matched: u32,
    pub missing: u32,
    pub unknown: u32,
    pub duplicates: u32,
    pub orphans: u32,
    pub recreated: u32,
    pub missing_ids: Vec<String>,
    pub unknown_ids: Vec<String>,
    /// Deliveries made or brought back to the queue by sending what was missing again.
    pub redelivered: u32,
    pub redelivered_at: Option<Timestamp>,
    pub redelivered_by: Option<String>,
    pub created_at: Timestamp,
}

/// What sending the missing events again did, one count for each thing that can become of one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resent {
    /// There was no delivery: one was made.
    pub created: u32,
    /// The delivery was taken or failed: it is due again.
    pub requeued: u32,
    /// The delivery was waiting already.
    pub waiting: u32,
    /// Set aside by a person, or the event is gone: left alone.
    pub skipped: u32,
}
