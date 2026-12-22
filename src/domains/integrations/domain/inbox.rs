//! What another system sends in: when it is believed, what became of it, and how long one that
//! cannot be processed is tried again.

use laravel::time::Timestamp;
use serde_json::Value;

use crate::shared::events::{hmac_hex, same_signature};

/// Seconds a report may take to arrive, or the sender's clock be off.
const TOLERANCE_SECONDS: u64 = 300;
/// As long an event id as a consumer can keep.
pub const EVENT_ID_MAX: usize = 120;
/// Minutes to wait after the first failure, the second, and so on. The next one is the last.
const RETRY_MINUTES: [i64; 4] = [1, 5, 30, 120];
/// Tries an event gets before it is dead: the first, and one after each wait.
pub const INBOX_TRIES: u32 = RETRY_MINUTES.len() as u32 + 1;
/// How long a try may take before another run may take the event up again.
pub const INBOX_LEASE_MINUTES: i64 = 5;
/// Events one run takes up for one tenant.
pub const INBOX_BATCH: u64 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxStatus {
    /// Stored, and not looked at yet.
    Received,
    /// Taken up by a run.
    Processing,
    Processed,
    /// Waiting to be tried again.
    Failed,
    /// Tried as often as it may be.
    Dead,
    /// Set aside by a person, with a reason.
    Discarded,
}

impl InboxStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Processing => "processing",
            Self::Processed => "processed",
            Self::Failed => "failed",
            Self::Dead => "dead",
            Self::Discarded => "discarded",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::Received,
            Self::Processing,
            Self::Processed,
            Self::Failed,
            Self::Dead,
            Self::Discarded,
        ]
        .into_iter()
        .find(|status| status.as_str() == value)
    }
}

/// What a consumer made of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumed {
    Applied,
    /// The consumer had it already.
    Duplicate,
    /// It changes nothing.
    Ignored,
    /// It names something nobody here knows, perhaps not yet: it is tried again.
    Unknown,
}

impl Consumed {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Duplicate => "duplicate",
            Self::Ignored => "ignored",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone)]
pub struct NewInbox {
    pub consumer: String,
    pub provider: String,
    pub event_id: String,
    /// The body exactly as it was signed.
    pub payload: String,
    pub correlation_id: String,
}

#[derive(Clone)]
pub struct InboxEvent {
    pub id: u64,
    pub consumer: String,
    pub provider: String,
    pub event_id: String,
    pub payload: String,
    pub status: InboxStatus,
    pub attempts: u32,
    pub result: Option<String>,
    pub error: Option<String>,
    pub correlation_id: Option<String>,
    pub received_at: Timestamp,
    pub next_attempt_at: Option<Timestamp>,
    pub processed_at: Option<Timestamp>,
    pub dead_at: Option<Timestamp>,
}

/// Whether `signature` is the sender's, over the time, the event's id and the body exactly as sent,
/// and the time is recent.
pub fn authentic(
    secret: &str,
    timestamp: &str,
    event_id: &str,
    content: &[u8],
    signature: &str,
    now: Timestamp,
) -> bool {
    let mut signed = format!("{timestamp}.{event_id}.").into_bytes();
    signed.extend_from_slice(content);
    let recent = timestamp
        .parse::<i64>()
        .is_ok_and(|at| now.as_second().abs_diff(at) <= TOLERANCE_SECONDS);

    same_signature(&hmac_hex(secret, &signed), signature) && recent
}

/// Minutes until the next try of an event tried `attempts` times without success, or `None` when
/// it has had its last.
pub fn retry_after(attempts: u32) -> Option<i64> {
    RETRY_MINUTES.get(attempts.saturating_sub(1) as usize).copied()
}

/// An error's words with what the sender wrote taken out, so that it can be logged.
pub fn scrubbed(error: &str, payload: &str) -> String {
    fn strings<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
        match value {
            Value::String(text) => found.push(text),
            Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
            Value::Object(fields) => fields.values().for_each(|field| strings(field, found)),
            _ => {}
        }
    }

    let written: Value = serde_json::from_str(payload).unwrap_or_default();
    let mut words = vec![payload];
    strings(&written, &mut words);
    // The longest first, so that a word inside another does not leave the rest of it behind.
    words.sort_by_key(|word| std::cmp::Reverse(word.len()));

    words
        .into_iter()
        .filter(|word| word.len() > 2)
        .fold(error.to_owned(), |said, word| said.replace(word, "[disunting]"))
}
