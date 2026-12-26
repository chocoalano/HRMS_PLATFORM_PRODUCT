//! The queue of what failed, from five sources, and what of an item's body may be shown.

use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::shared::events::catalog::{self, Class, Entry, FREE_TEXT_KEYS};

/// Items listed, and taken from each source for the list.
pub const LIST_MAX: u64 = 200;
/// Items one call sends again.
pub const BULK_MAX: usize = 100;
/// Characters of the reason for setting an item aside.
pub const REASON_MAX: usize = 500;
/// What stands where a value may not be shown.
pub const HIDDEN: &str = "[disembunyikan]";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Outbox,
    Webhook,
    Accounting,
    Inbox,
    Notification,
}

impl Source {
    pub const ALL: [Self; 5] = [
        Self::Outbox,
        Self::Webhook,
        Self::Accounting,
        Self::Inbox,
        Self::Notification,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Outbox => "outbox",
            Self::Webhook => "webhook",
            Self::Accounting => "accounting",
            Self::Inbox => "inbox",
            Self::Notification => "notification",
        }
    }

    /// What an item of the source is called where the audit trail points at it.
    pub const fn object(self) -> &'static str {
        match self {
            Self::Outbox => "outbox_event",
            Self::Webhook => "webhook_delivery",
            Self::Accounting => "accounting_delivery",
            Self::Inbox => "inbox_event",
            Self::Notification => "notification_delivery",
        }
    }
}

/// One item that waits for a person. It holds nothing of what was sent.
#[derive(Clone, Debug, PartialEq)]
pub struct DeadLetter {
    pub source: Source,
    pub id: u64,
    /// The event's name, or the kind of thing.
    pub event: String,
    /// The event id or the key the item is known by.
    pub reference: String,
    /// The subscription, the consumer or the channel it was on its way to.
    pub target: Option<String>,
    pub attempts: u32,
    pub error: Option<String>,
    pub failed_at: Timestamp,
}

/// A body with what may not be shown taken out: only the keys the catalog promises are in it. Only the
/// functions here make one.
#[derive(Clone, Debug, PartialEq)]
pub struct Masked(Value);

impl Masked {
    pub fn value(&self) -> &Value {
        &self.0
    }
}

/// The body of an event by what the catalog says of it. A key the catalog promises is there, with its
/// value or that it is withheld; a key it does not promise is not there at all, and neither is its value.
pub fn mask(event: &str, payload: &Value) -> Masked {
    let Some(fields) = payload.as_object() else {
        return Masked(json!(HIDDEN));
    };
    let Some(entry) = catalog::find(event) else {
        return Masked(json!({}));
    };
    let masked = fields
        .iter()
        .filter(|(key, _)| entry.keys.contains(&key.as_str()))
        .map(|(key, value)| {
            (
                key.clone(),
                if may_show(entry, key, value) {
                    value.clone()
                } else {
                    json!(HIDDEN)
                },
            )
        });

    Masked(Value::Object(masked.collect()))
}

/// What is told of an email that was not sent: nothing of its words or whom it is for.
pub fn mask_notice(channel: &str, kind: &str, notification_id: u64) -> Masked {
    Masked(json!({ "channel": channel, "kind": kind, "notification_id": notification_id }))
}

/// A key the catalog promises, never one that holds what a person wrote, and in an event about a
/// person or money only one that points at a record.
fn may_show(entry: &Entry, key: &str, value: &Value) -> bool {
    entry.keys.contains(&key)
        && !FREE_TEXT_KEYS.contains(&key)
        && is_plain(value)
        && (entry.class == Class::Operational || points_at_a_record(key))
}

/// The number of a record, a version or a period. The kind of leave is not: it may say that someone
/// is ill.
fn points_at_a_record(key: &str) -> bool {
    key != "leave_type_id"
        && (key == "id"
            || key.ends_with("_id")
            || key.ends_with("_ids")
            || matches!(
                key,
                "version" | "from_version" | "to_version" | "rule_version" | "period" | "revision"
            ))
}

/// One value, or a list of them: nothing nested, whose keys nobody has judged.
fn is_plain(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().all(|item| !item.is_array() && !item.is_object()),
        Value::Object(_) => false,
        _ => true,
    }
}
