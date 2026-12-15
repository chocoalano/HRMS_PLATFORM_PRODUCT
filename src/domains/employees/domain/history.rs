//! What a master record was and became, with the day each change holds from and why.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Snapshot;

/// Where a change came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum HistorySource {
    Form,
    Import,
    /// The person, on their own profile.
    Profile,
    /// A change recorded for later, on its day.
    System,
}

/// Why a record changed and from which day that holds.
#[derive(Clone, Debug)]
pub struct Note {
    pub reason: String,
    pub effective_date: Date,
    pub source: HistorySource,
}

/// One field of a change. Both values are `None` for those that are never kept in the history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl FieldChange {
    /// The values of these fields as the two records have them.
    pub fn between(before: Option<&Snapshot>, after: &Snapshot, fields: &[&str]) -> Vec<Self> {
        let value = |record: &Snapshot, field: &str| match record.value().get(field) {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(text.clone()),
            Some(other) => Some(other.to_string()),
        };

        fields
            .iter()
            .map(|field| Self {
                field: (*field).to_owned(),
                before: before.and_then(|record| value(record, field)),
                after: value(after, field),
            })
            .collect()
    }

    /// Every field the record has a value for, as one that did not exist before.
    pub fn of_new(record: &Snapshot) -> Vec<Self> {
        let fields: Vec<&str> = record
            .value()
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(name, value)| !value.is_null() && name.as_str() != "user_id")
            .map(|(name, _)| name.as_str())
            .collect();

        Self::between(None, record, &fields)
    }

    /// Only the name, for numbers the history must not repeat.
    pub fn named(field: &str) -> Self {
        Self {
            field: field.to_owned(),
            before: None,
            after: None,
        }
    }
}

/// One change as it is kept. `actor_sub` is `None` for what the system did on its own.
#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub id: u64,
    pub changes: Vec<FieldChange>,
    pub reason: String,
    pub effective_date: Date,
    pub source: HistorySource,
    pub actor_sub: Option<String>,
    pub created_at: Timestamp,
}
