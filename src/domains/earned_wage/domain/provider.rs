//! The provider that pays an employee, and what it says. The company holds the licence and the
//! agreement with it; this application only calls it, and says when it does not know what happened.

use std::fmt;

use serde_json::Value;

use super::{ProviderKind, Sandbox};

/// The contract a provider is called and answers in.
pub const PROVIDER_CONTRACT: &str = "hrms.earned_wage.provider.v1";
/// The event name of a call that asks the provider to pay.
pub const DISBURSE_EVENT: &str = "hrms.earned_wage.disbursement.v1";
/// The event name of a call that asks how a payment went.
pub const STATUS_EVENT: &str = "hrms.earned_wage.status.v1";

/// Where a payment goes and what signs the call. It cannot be printed with the secret.
#[derive(Clone)]
pub struct ProviderTarget {
    pub kind: ProviderKind,
    pub url: Option<String>,
    pub secret: Option<String>,
    pub sandbox: Sandbox,
}

impl fmt::Debug for ProviderTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProviderTarget")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// What the provider is asked to pay.
#[derive(Clone, Debug)]
pub struct Disbursement {
    pub reference: String,
    pub amount: i64,
    pub employee_number: String,
    pub employee_name: String,
}

/// How a payment came out of a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disbursed {
    Paid {
        provider_reference: Option<String>,
    },
    /// Refused for good, or never sent: no money went.
    Failed(&'static str),
    /// Sent, and the answer is missing or cannot be taken: the money may have gone.
    Unknown(&'static str),
}

/// How a payment stands, as the provider says when asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    Paid {
        provider_reference: Option<String>,
    },
    Failed(&'static str),
    /// The provider has it and has not finished.
    Pending,
    /// The provider has never heard of the reference, so sending it again, under the same one, is safe.
    NotFound,
    /// No answer.
    Unknown(&'static str),
}

pub const ERROR_REFUSED: &str = "Penyedia menolak penarikan ini";
pub const ERROR_UNREACHABLE: &str = "Penyedia tidak dapat dihubungi";
pub const ERROR_TIMED_OUT: &str = "Penyedia tidak menjawab dalam 10 detik";
pub const ERROR_UNREADABLE: &str = "Jawaban penyedia tidak sesuai kontrak";
pub const ERROR_FORBIDDEN: &str = "Alamat penyedia mengarah ke jaringan internal dan ditolak";
pub const ERROR_SETUP: &str = "Penyedia belum diatur lengkap";
pub const ERROR_OFF: &str = "Penarikan dimatikan sebelum dikirim";
pub const ERROR_CONFIRMED: &str = "Dipastikan tidak dibayar oleh Finance";
pub const ERROR_NEVER_SENT: &str = "Penyedia tidak pernah menerima penarikan ini";
pub const ERROR_SANDBOX: &str = "Sandbox disetel untuk menolak";
pub const ERROR_PENDING: &str = "Penyedia belum selesai memproses";

/// What a provider answered to a payment, by its status line and body. A refusal in the 4xx is for
/// good (except to be told to wait); a server error, a missing answer or an answer out of the
/// contract is not known, since the provider may have paid.
pub fn parse_disbursed(status: u16, body: &str) -> Disbursed {
    if (400..500).contains(&status) && !matches!(status, 408 | 425 | 429) {
        return Disbursed::Failed(ERROR_REFUSED);
    }
    if !(200..300).contains(&status) {
        return Disbursed::Unknown(ERROR_UNREADABLE);
    }
    let Some(value) = answer(body) else {
        return Disbursed::Unknown(ERROR_UNREADABLE);
    };
    match value["status"].as_str() {
        Some("paid") => Disbursed::Paid {
            provider_reference: reference_of(&value),
        },
        Some("failed") => Disbursed::Failed(ERROR_REFUSED),
        _ => Disbursed::Unknown(ERROR_PENDING),
    }
}

/// What a provider answered to a question about a payment.
pub fn parse_checked(status: u16, body: &str) -> Checked {
    if status == 404 {
        return Checked::NotFound;
    }
    if !(200..300).contains(&status) {
        return Checked::Unknown(ERROR_UNREADABLE);
    }
    let Some(value) = answer(body) else {
        return Checked::Unknown(ERROR_UNREADABLE);
    };
    match value["status"].as_str() {
        Some("paid") => Checked::Paid {
            provider_reference: reference_of(&value),
        },
        Some("failed") => Checked::Failed(ERROR_REFUSED),
        Some("pending") => Checked::Pending,
        Some("not_found") => Checked::NotFound,
        _ => Checked::Unknown(ERROR_UNREADABLE),
    }
}

fn answer(body: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(body).ok()?;

    (value["contract"] == PROVIDER_CONTRACT).then_some(value)
}

fn reference_of(value: &Value) -> Option<String> {
    value["provider_reference"]
        .as_str()
        .map(|text| text.trim().chars().take(100).collect::<String>())
        .filter(|text| !text.is_empty())
}
