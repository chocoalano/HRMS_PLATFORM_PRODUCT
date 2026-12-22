//! What is sent to the accounting system, and where each delivery stands.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    /// Waiting for its first try, or for the next one.
    Pending,
    /// The receiver answered 2xx. That is received, not acknowledged: finance still acknowledges.
    Accepted,
    /// Tried as often as it may be. It waits in the failed queue until someone sends it again.
    Failed,
    /// Its period was opened again, so what it carries is not what finance should have.
    Cancelled,
    /// Set aside by a person, with a reason.
    Discarded,
}

impl DeliveryStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Discarded => "discarded",
        }
    }
}

/// What is to be sent: an event, under the key that tells its repeats apart, with its body fixed
/// for good.
#[derive(Clone, Debug)]
pub struct Outgoing {
    pub event_name: String,
    pub idempotency_key: String,
    pub subject: String,
    pub body: String,
    pub correlation_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Delivery {
    pub id: u64,
    pub event_name: String,
    pub idempotency_key: String,
    pub subject: String,
    pub body: String,
    pub correlation_id: Option<String>,
    pub status: DeliveryStatus,
    /// Tries since it was made, or since it was sent again.
    pub attempts: u32,
    pub resends: u32,
    pub next_attempt_at: Option<Timestamp>,
    pub last_attempt_at: Option<Timestamp>,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub accepted_at: Option<Timestamp>,
    pub failed_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

/// How a try ended, told without the address, which may hold a token, and without what the receiver
/// said, which is not ours to keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted(u16),
    /// Answered, but not with 2xx. A redirect is one: it is not followed.
    Rejected(u16),
    Unreachable,
    TimedOut,
    /// The address leads inside the platform's network.
    Forbidden,
    /// There is no active endpoint to send to.
    NoEndpoint,
}

impl Outcome {
    pub fn status(self) -> Option<i32> {
        match self {
            Self::Accepted(code) | Self::Rejected(code) => Some(i32::from(code)),
            _ => None,
        }
    }

    pub fn is_accepted(self) -> bool {
        matches!(self, Self::Accepted(_))
    }

    pub fn describe(self) -> String {
        match self {
            Self::Accepted(code) => format!("Diterima penerima (HTTP {code})"),
            Self::Rejected(code) if (300..400).contains(&code) => {
                format!("Penerima mengalihkan permintaan (HTTP {code}); pengalihan tidak diikuti")
            }
            Self::Rejected(code) => format!("Penerima menjawab HTTP {code}"),
            Self::Unreachable => "Penerima tidak dapat dihubungi".to_owned(),
            Self::TimedOut => "Penerima tidak menjawab dalam 10 detik".to_owned(),
            Self::Forbidden => "Alamat penerima mengarah ke jaringan internal dan ditolak".to_owned(),
            Self::NoEndpoint => "Tidak ada titik akuntansi yang aktif".to_owned(),
        }
    }
}
