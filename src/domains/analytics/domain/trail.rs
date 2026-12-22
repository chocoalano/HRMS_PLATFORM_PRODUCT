//! What a reader of the trail is shown of a row. A row is never changed, so what is shown is decided
//! when it is read, and every row that leaves goes through `mask`: the actor by name, the action in
//! words, the object of an employee by their number, the `meta` only where the taxonomy says which of
//! its keys say nothing about a person, and the fingerprints cut short.

use std::collections::HashMap;

use laravel::time::Timestamp;
use serde_json::{Map, Value};

use super::governance::Correction;
use super::taxonomy::{self, Category, Object};
use crate::shared::tenancy::branch_access::Seen;

pub const DEFAULT_LIMIT: u32 = 50;
pub const MAX_LIMIT: u32 = 200;
/// How many rows the chain of one correlation id holds.
pub const CHAIN_LIMIT: u32 = 200;
/// How much of a fingerprint is shown: enough to tell two apart, not enough to be worth keeping.
pub const HASH_SHOWN: usize = 8;
/// The longest text of `meta` that is shown whole.
pub const TEXT_SHOWN: usize = 120;
/// The most items of a list of `meta` that are shown.
pub const ITEMS_SHOWN: usize = 20;

/// What is asked of the trail. Never the tenant: the server knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrailFilter {
    pub by_sub: Option<String>,
    pub action: Option<String>,
    pub category: Option<Category>,
    pub object: Option<Object>,
    pub from: Option<Timestamp>,
    pub until: Option<Timestamp>,
    pub correlation_id: Option<String>,
    /// Only rows older than this one: the cursor of the page before.
    pub before: Option<u64>,
    /// Zero is the default.
    pub limit: u32,
}

impl TrailFilter {
    /// The most rows one page holds: the default when none was asked for, else at least one and no
    /// more than the cap.
    pub fn bounded(&self) -> u32 {
        match self.limit {
            0 => DEFAULT_LIMIT,
            asked => asked.clamp(1, MAX_LIMIT),
        }
    }

    /// The actions the row may have, from the action and the category asked for; `None` is any. An
    /// action that is not of the category asked for matches nothing.
    pub fn actions(&self) -> Option<Vec<String>> {
        match (&self.action, self.category) {
            (None, None) => None,
            (Some(action), None) => Some(vec![action.clone()]),
            (None, Some(category)) => Some(taxonomy::actions_of(category).into_iter().map(str::to_owned).collect()),
            (Some(action), Some(category)) => Some(if taxonomy::category_of(action) == Some(category) {
                vec![action.clone()]
            } else {
                Vec::new()
            }),
        }
    }

    /// The subject an object is written under in the trail.
    pub fn subject(&self) -> Option<String> {
        self.object
            .as_ref()
            .map(|object| format!("{}:{}", object.kind, object.id))
    }
}

/// A row of the trail as the table holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Raw {
    pub id: u64,
    pub action: String,
    pub subject: Option<String>,
    pub actor_sub: Option<String>,
    pub correlation_id: Option<String>,
    pub purpose: Option<String>,
    pub meta: Value,
    pub before_hash: Option<String>,
    pub after_hash: Option<String>,
    pub created_at: Timestamp,
}

/// An employee, as the reader may name them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staff {
    pub number: String,
    pub name: String,
}

/// Who the names are of: the actors by the platform's id, and the employees by their id.
#[derive(Clone, Debug, Default)]
pub struct Directory {
    pub accounts: HashMap<String, String>,
    pub people: HashMap<u64, Staff>,
}

/// What the person who reads is allowed to know of the people in the rows.
#[derive(Clone, Debug)]
pub struct Viewer {
    /// Whether the person holds `employees.view`: without it an employee is a number.
    pub names: bool,
    /// The employees their view reaches; `None` is everyone.
    pub seen: Seen,
}

impl Viewer {
    pub fn sees(&self, employee_id: u64) -> bool {
        self.seen.as_ref().is_none_or(|seen| seen.contains(&employee_id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actor {
    pub sub: String,
    /// The name on the account; none once the account is gone.
    pub name: Option<String>,
}

/// What a row is about, as far as the reader may be told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    /// What is shown in a line: the number of an employee, else the subject as written.
    pub text: String,
    pub kind: Option<String>,
    pub id: Option<u64>,
    /// Only for an employee, and only for a reader who may name them.
    pub name: Option<String>,
}

/// One row of the trail, as a reader sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub at: Timestamp,
    pub actor: Option<Actor>,
    pub action: String,
    /// In Indonesian; none for an action nobody classified.
    pub label: Option<String>,
    pub category: Option<Category>,
    pub sensitive: bool,
    pub subject: Option<Subject>,
    pub correlation_id: Option<String>,
    pub purpose: Option<String>,
    /// Only what the taxonomy lets be shown of it; none when all of it is hidden.
    pub meta: Option<Map<String, Value>>,
    pub before: Option<String>,
    pub after: Option<String>,
    /// What the keepers of the trail wrote beside the row.
    pub corrections: Vec<Correction>,
}

/// A page of the trail, the newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub entries: Vec<Entry>,
    /// Pass it as `before` for the next page; none at the end.
    pub next: Option<u64>,
}

/// Where a hop of a chain was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HopSource {
    Outbox,
    Delivery,
}

/// What came of a correlation id outside the trail: an event left for the platform, a delivery to
/// another system. As the tables hold it, with no body and no error text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawHop {
    pub source: HopSource,
    pub name: String,
    pub subject: String,
    pub at: Timestamp,
    /// `pending`, `published`, `failed`, `accepted` or `cancelled`.
    pub state: String,
    pub attempts: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hop {
    pub source: HopSource,
    pub name: String,
    pub subject: Subject,
    pub at: Timestamp,
    pub state: String,
    pub attempts: u32,
}

/// Everything one correlation id left: the rows, the events, the deliveries.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub correlation_id: String,
    /// The oldest first.
    pub audit: Vec<Entry>,
    pub hops: Vec<Hop>,
}

/// Why the trail was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailRefusal {
    /// The trail is read by those who hold `audit.view`.
    NotAllowed,
}

impl TrailRefusal {
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotAllowed => "Anda tidak punya akses ke jejak audit.",
        }
    }
}

/// The fingerprint cut short, and nothing after it.
pub fn shorten(hash: &str) -> String {
    hash.chars().take(HASH_SHOWN).collect()
}

/// What of `meta` may be shown for the action: the keys the taxonomy allows, with values that are no
/// more than a number, a flag, a short text or a short list of them. An action nobody classified shows
/// none of it, since nobody knows what it holds.
pub fn shown_meta(action: &str, meta: &Value) -> Option<Map<String, Value>> {
    taxonomy::classify(action)?;
    let mut shown = Map::new();
    if let Value::Object(fields) = meta {
        for key in taxonomy::meta_keys(action) {
            if let Some(value) = fields.get(*key).and_then(plain) {
                shown.insert((*key).to_owned(), value);
            }
        }
    }

    Some(shown)
}

/// A value that is no more than a number, a flag, a text or a list of them; the rest is not shown.
fn plain(value: &Value) -> Option<Value> {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => Some(value.clone()),
        Value::String(text) => Some(Value::String(text.chars().take(TEXT_SHOWN).collect())),
        Value::Array(items) => Some(Value::Array(
            items
                .iter()
                .take(ITEMS_SHOWN)
                .filter(|item| !matches!(item, Value::Array(_) | Value::Object(_)))
                .filter_map(plain)
                .collect(),
        )),
        Value::Object(_) => None,
    }
}

/// What a subject says to this reader: an employee by their number, and by their name only to one who
/// may name employees and whose view reaches them; anything else as it was written.
pub fn subject_of(subject: &str, viewer: &Viewer, directory: &Directory) -> Subject {
    let Some(object) = taxonomy::object_of(subject) else {
        return Subject {
            text: subject.to_owned(),
            kind: None,
            id: None,
            name: None,
        };
    };
    let staff = (object.kind == "employee")
        .then(|| directory.people.get(&object.id))
        .flatten();

    Subject {
        text: staff.map_or_else(|| subject.to_owned(), |staff| staff.number.clone()),
        name: staff
            .filter(|_| viewer.names && viewer.sees(object.id))
            .map(|staff| staff.name.clone()),
        kind: Some(object.kind),
        id: Some(object.id),
    }
}

/// A row as the reader may see it.
pub fn mask(raw: Raw, viewer: &Viewer, directory: &Directory) -> Entry {
    let classified = taxonomy::classify(&raw.action);

    Entry {
        id: raw.id,
        at: raw.created_at,
        actor: raw.actor_sub.map(|sub| Actor {
            name: directory.accounts.get(&sub).cloned(),
            sub,
        }),
        label: classified.map(|found| found.label.to_owned()),
        category: classified.map(|found| found.category),
        sensitive: classified.is_some_and(|found| found.sensitive),
        subject: raw.subject.as_deref().map(|text| subject_of(text, viewer, directory)),
        correlation_id: raw.correlation_id,
        purpose: raw.purpose,
        meta: shown_meta(&raw.action, &raw.meta),
        before: raw.before_hash.as_deref().map(shorten),
        after: raw.after_hash.as_deref().map(shorten),
        corrections: Vec::new(),
        action: raw.action,
    }
}

/// A hop of a chain as the reader may see it.
pub fn mask_hop(raw: RawHop, viewer: &Viewer, directory: &Directory) -> Hop {
    Hop {
        source: raw.source,
        name: raw.name,
        subject: subject_of(&raw.subject, viewer, directory),
        at: raw.at,
        state: raw.state,
        attempts: raw.attempts,
    }
}
