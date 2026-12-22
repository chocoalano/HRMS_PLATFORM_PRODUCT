//! Keeping the trail: how long each kind of row is kept, what is held back from disposal by a legal
//! hold, and what the keepers wrote beside a row that was wrong. Nothing here changes or removes a row
//! of the trail; the application only says which rows are past their time and not held.

use laravel::time::Timestamp;

use super::taxonomy::{Category, Object};

/// No kind of row is kept for less.
pub const MIN_RETENTION_YEARS: u32 = 5;
pub const MAX_RETENTION_YEARS: u32 = 50;
/// The longest a reason is.
pub const REASON_MAX: usize = 500;

/// How long the rows of a category are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retention {
    pub category: Category,
    pub years: u32,
    pub set_by_sub: String,
    pub updated_at: Timestamp,
}

/// What a legal hold keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoldScope {
    /// Whatever is about the object.
    Object(Object),
    /// Whatever the person did.
    Actor(String),
    /// Whatever was written in the period, both days included.
    Period { from: Timestamp, until: Timestamp },
}

impl HoldScope {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Object(_) => "object",
            Self::Actor(_) => "actor",
            Self::Period { .. } => "period",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub by_sub: String,
    pub at: Timestamp,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    pub id: u64,
    pub scope: HoldScope,
    pub reason: String,
    pub placed_by_sub: String,
    pub placed_at: Timestamp,
    /// Set once the hold is released; it is not deleted.
    pub released: Option<Release>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHold {
    pub scope: HoldScope,
    pub reason: String,
    pub placed_by_sub: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorrectionKind {
    /// A note beside the row.
    Annotation,
    /// The row was wrong, and the note says what is right.
    Supersedes,
}

impl CorrectionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Annotation => "annotation",
            Self::Supersedes => "supersedes",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Annotation, Self::Supersedes]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

/// A note the keepers wrote beside a row. The row itself is as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Correction {
    pub id: u64,
    pub audit_event_id: u64,
    pub kind: CorrectionKind,
    pub reason: String,
    pub by_sub: String,
    pub at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewCorrection {
    pub audit_event_id: u64,
    pub kind: CorrectionKind,
    pub reason: String,
    pub by_sub: String,
}

/// How many rows of a category, written in a month, are past their time and held by nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disposable {
    pub category: Category,
    /// `2026-01`.
    pub month: String,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisposableReport {
    /// The rules the count rests on; a category with none is never counted.
    pub rules: Vec<Retention>,
    pub months: Vec<Disposable>,
    pub total: u64,
    pub as_of: Timestamp,
}

/// Why a keeping act was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditRefusal {
    /// The act is of those who hold `audit.manage`, or `audit.view` for reading.
    NotAllowed,
    /// A row or a hold the tenant does not have.
    NotFound,
    ReasonRequired,
    ReasonTooLong,
    RetentionTooShort,
    RetentionTooLong,
    /// A hold on nothing, or on a period that ends before it starts.
    BadScope,
    AlreadyReleased,
}

impl AuditRefusal {
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotAllowed => "Anda tidak punya akses ke tata kelola jejak audit.",
            Self::NotFound => "Data tidak ditemukan.",
            Self::ReasonRequired => "Isi alasannya.",
            Self::ReasonTooLong => "Alasan paling banyak 500 karakter.",
            Self::RetentionTooShort => "Masa simpan jejak audit tidak boleh kurang dari 5 tahun.",
            Self::RetentionTooLong => "Masa simpan jejak audit paling lama 50 tahun.",
            Self::BadScope => "Lingkup penahanan tidak sah.",
            Self::AlreadyReleased => "Penahanan ini sudah dilepas.",
        }
    }
}

/// The reason, trimmed, if it says anything and fits.
pub fn reason(text: &str) -> Result<String, AuditRefusal> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AuditRefusal::ReasonRequired);
    }
    if text.chars().count() > REASON_MAX {
        return Err(AuditRefusal::ReasonTooLong);
    }

    Ok(text.to_owned())
}

/// The years of a rule, if they are what a rule may say.
pub fn years(years: u32) -> Result<u32, AuditRefusal> {
    if years < MIN_RETENTION_YEARS {
        return Err(AuditRefusal::RetentionTooShort);
    }
    if years > MAX_RETENTION_YEARS {
        return Err(AuditRefusal::RetentionTooLong);
    }

    Ok(years)
}

/// A hold's scope, if it says what it holds.
pub fn scope(scope: HoldScope) -> Result<HoldScope, AuditRefusal> {
    match scope {
        HoldScope::Object(object) => {
            let plain = !object.kind.is_empty()
                && object
                    .kind
                    .chars()
                    .all(|letter| letter.is_ascii_lowercase() || letter == '_');
            if plain && object.id > 0 && i64::try_from(object.id).is_ok() {
                Ok(HoldScope::Object(object))
            } else {
                Err(AuditRefusal::BadScope)
            }
        }
        HoldScope::Actor(sub) => match sub.trim() {
            "" => Err(AuditRefusal::BadScope),
            sub => Ok(HoldScope::Actor(sub.to_owned())),
        },
        HoldScope::Period { from, until } if from <= until => Ok(HoldScope::Period { from, until }),
        HoldScope::Period { .. } => Err(AuditRefusal::BadScope),
    }
}
