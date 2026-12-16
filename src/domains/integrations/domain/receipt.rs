//! Reading a receipt: what a tenant sends to a reader, on what contract the reader answers, and what
//! of its answer is believed. A reading is only a proposal: the person who claims decides.

use std::fmt;

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The contract a reader is called and answers in.
pub const READER_CONTRACT: &str = "hrms.receipt.reader.v1";
/// The event name of the call.
pub const READ_EVENT: &str = "hrms.receipt.read.v1";
/// The wording a person agrees to when they switch the reader on. A new wording is a new version.
pub const READER_DECLARATION: &str = "hrms.receipt.reader.declaration.v1";
/// The most a total may be, as a claim's amount may be.
const MAX_TOTAL: i64 = 1_000_000_000_000;
const MERCHANT_MAX: usize = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReaderProvider {
    /// Answers by itself, for trying the feature out. Nothing leaves the application.
    Sandbox,
    /// A service of the company's own, on the contract in the task's README.
    HttpV1,
}

impl ReaderProvider {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sandbox => "sandbox",
            Self::HttpV1 => "http_v1",
        }
    }
}

/// What the sandbox answers, so that a test or a demo can see each way a reading goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SandboxReading {
    Read,
    /// Nothing recognised.
    Empty,
    Failed,
}

impl SandboxReading {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Empty => "empty",
            Self::Failed => "failed",
        }
    }
}

/// What a page may know of the reader. The secret is not here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderSettings {
    pub enabled: bool,
    pub provider: ReaderProvider,
    pub url: Option<String>,
    pub has_secret: bool,
    pub sandbox: SandboxReading,
    pub declared_by_sub: Option<String>,
    pub declared_at: Option<Timestamp>,
    pub declaration_version: Option<String>,
}

impl Default for ReaderSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: ReaderProvider::Sandbox,
            url: None,
            has_secret: false,
            sandbox: SandboxReading::Read,
            declared_by_sub: None,
            declared_at: None,
            declaration_version: None,
        }
    }
}

/// Where a receipt is sent and what signs it. It cannot be printed with the secret.
#[derive(Clone)]
pub struct ReaderTarget {
    pub provider: ReaderProvider,
    pub url: Option<String>,
    pub secret: Option<String>,
    pub sandbox: SandboxReading,
}

impl fmt::Debug for ReaderTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReaderTarget")
            .field("provider", &self.provider)
            .finish_non_exhaustive()
    }
}

/// What the reader made of a receipt. Every part may be missing: it says what it could read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub merchant: Option<String>,
    pub date: Option<Date>,
    pub total: Option<i64>,
    /// How sure the reader is, in basis points (10 000 is certain).
    pub confidence_bps: Option<u16>,
}

impl Reading {
    pub const fn is_empty(&self) -> bool {
        self.merchant.is_none() && self.date.is_none() && self.total.is_none()
    }
}

/// A receipt as uploaded.
#[derive(Clone, Copy)]
pub struct ReceiptFile<'a> {
    pub name: &'a str,
    pub contents: &'a [u8],
}

impl ReceiptFile<'_> {
    /// What the file is, from the end of its name, which is all that upload validation allows.
    pub fn mime(&self) -> &'static str {
        let name = self.name.to_ascii_lowercase();
        if name.ends_with(".pdf") {
            "application/pdf"
        } else if name.ends_with(".png") {
            "image/png"
        } else {
            "image/jpeg"
        }
    }
}

/// Why there is no reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The tenant has not switched the reader on, so the file was not sent anywhere.
    Disabled,
    /// The reader could not be reached, or did not answer in the contract. Told without what it said.
    Failed,
}

/// What a reader answered, if it answered in the contract: `{contract, merchant, date, total,
/// confidence}` with every part optional. A part that is not what it should be is left out, not
/// guessed at.
pub fn parse_reading(body: &str) -> Option<Reading> {
    let value: Value = serde_json::from_str(body).ok()?;
    if value["contract"] != READER_CONTRACT {
        return None;
    }
    let merchant = value["merchant"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| name.chars().take(MERCHANT_MAX).collect::<String>());
    let date = value["date"].as_str().and_then(|day| day.parse::<Date>().ok());
    let total = value["total"].as_i64().filter(|total| (1..=MAX_TOTAL).contains(total));
    let confidence_bps = value["confidence"]
        .as_f64()
        .filter(|confidence| (0.0..=1.0).contains(confidence))
        .map(|confidence| (confidence * 10_000.0).round() as u16);

    Some(Reading {
        merchant,
        date,
        total,
        confidence_bps,
    })
}

/// The hex of a receipt's SHA-256: what a reading is kept under, and what the reader is told.
pub fn digest(contents: &[u8]) -> String {
    Sha256::digest(contents)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
