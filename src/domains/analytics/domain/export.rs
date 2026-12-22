//! The export of a report's file: who may ask, who must agree, and how long the grant lasts. A grant is a
//! row of the requests for exports, shared with the file of identity numbers; here is only what a
//! report's grant is, and the rules it follows are those of that file, but for what each kind of row
//! says of itself.

use laravel::time::Timestamp;
use laravel::time::civil::{DateTime, Weekday};

use super::fields::Classification;

/// How long an approval lets the file be taken.
pub const HOURS_TO_DOWNLOAD: i64 = 24;
/// How many times a grant gives the file.
pub const DOWNLOADS: u32 = 1;
/// The company's working day, by its own clocks: from this hour on, and until the next.
pub const WORK_FROM_HOUR: i8 = 7;
pub const WORK_UNTIL_HOUR: i8 = 19;

/// What the file is made into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Xlsx,
    Pdf,
}

impl ExportFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Pdf => "pdf",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Csv, Self::Xlsx, Self::Pdf]
            .into_iter()
            .find(|format| format.as_str() == text)
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Pdf => "application/pdf",
        }
    }
}

/// What the person has to hold to ask: the view of analytics, or the right to export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    View,
    Export,
}

/// What a class of report asks of an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    pub holds: Holds,
    /// The asker says what it is for.
    pub needs_purpose: bool,
    /// Someone else agrees before the file is given.
    pub needs_approval: bool,
}

/// The rule of the class: nothing is asked of what holds no one in particular, a purpose of what
/// is about people, and the agreement of another of what is about their money or their assessment.
/// Whether people's own rows wait for an agreement is the tenant's to say.
pub fn gate(class: Classification, confidential_needs_approval: bool) -> Gate {
    match class {
        Classification::Internal => Gate {
            holds: Holds::View,
            needs_purpose: false,
            needs_approval: false,
        },
        Classification::Confidential => Gate {
            holds: Holds::Export,
            needs_purpose: true,
            needs_approval: confidential_needs_approval,
        },
        Classification::Sensitive => Gate {
            holds: Holds::Export,
            needs_purpose: true,
            needs_approval: true,
        },
    }
}

/// How the table writes a class.
pub const fn class_name(class: Classification) -> &'static str {
    match class {
        Classification::Internal => "internal",
        Classification::Confidential => "confidential",
        Classification::Sensitive => "sensitive",
    }
}

pub fn class_parse(text: &str) -> Option<Classification> {
    [
        Classification::Internal,
        Classification::Confidential,
        Classification::Sensitive,
    ]
    .into_iter()
    .find(|class| class_name(*class) == text)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pending,
    Approved,
    Rejected,
}

impl Verdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Pending, Self::Approved, Self::Rejected]
            .into_iter()
            .find(|verdict| verdict.as_str() == text)
    }
}

/// Where a grant stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantState {
    /// Nobody has decided yet.
    Pending,
    Rejected,
    /// The file may be taken.
    Approved,
    /// Taken back before it was used up.
    Revoked,
    /// Approved, and too long ago.
    Expired,
    /// Given as many times as it allows.
    Spent,
}

impl GrantState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Rejected => "rejected",
            Self::Approved => "approved",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
            Self::Spent => "spent",
        }
    }
}

/// A report's export as the row keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Grant {
    pub id: u64,
    /// The run whose file it gives: the tenant's own number of it.
    pub run_id: u64,
    pub requested_by_sub: String,
    /// Empty when the class asks for none.
    pub purpose: String,
    pub format: ExportFormat,
    pub class: Classification,
    pub verdict: Verdict,
    pub decided_by_sub: Option<String>,
    pub expires_at: Option<Timestamp>,
    /// What is printed on the file, and found again in the row.
    pub watermark: String,
    pub max_downloads: u32,
    pub download_count: u32,
    pub revoked_at: Option<Timestamp>,
    pub alerted_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

impl Grant {
    /// Where the grant stands at `now`. Taking back outranks being used up, which outranks lapsing.
    pub fn state(&self, now: Timestamp) -> GrantState {
        match self.verdict {
            Verdict::Pending => GrantState::Pending,
            Verdict::Rejected => GrantState::Rejected,
            Verdict::Approved if self.revoked_at.is_some() => GrantState::Revoked,
            Verdict::Approved if self.download_count >= self.max_downloads => GrantState::Spent,
            Verdict::Approved if self.expires_at.is_some_and(|until| now <= until) => GrantState::Approved,
            Verdict::Approved => GrantState::Expired,
        }
    }
}

/// What the repository is given to start a grant with.
#[derive(Clone, Debug, PartialEq)]
pub struct NewGrant {
    pub run_id: u64,
    pub requested_by_sub: String,
    pub purpose: String,
    pub format: ExportFormat,
    pub class: Classification,
    pub verdict: Verdict,
    pub decided_by_sub: Option<String>,
    pub expires_at: Option<Timestamp>,
    pub watermark: String,
}

/// Whether the clocks of the company say it is outside the working day, or a day of rest.
pub fn after_hours(local: DateTime) -> bool {
    let rest = matches!(local.weekday(), Weekday::Saturday | Weekday::Sunday);

    rest || !(WORK_FROM_HOUR..WORK_UNTIL_HOUR).contains(&local.hour())
}

/// Why an export was not asked for, decided, or given. What the person reads is a fixed sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportRefusal {
    /// No such report, run or export for this person.
    NotFound,
    /// The person does not hold what the class asks.
    NotAllowed,
    /// The run has no file to give: it is not over, it failed, or its file was cleared away.
    NotReady,
    PurposeRequired,
    PurposeTooLong,
    /// Nobody approves what they asked for themselves.
    OwnRequest,
    /// The person may not decide what this class asks to be decided.
    NotApprover,
    AlreadyDecided,
    /// Nothing to take back: it was taken back, or used up.
    NotRevocable,
    /// Nobody has approved it yet.
    NotApproved,
    Rejected,
    Revoked,
    Expired,
    /// The file was given already, as many times as the grant allows.
    Spent,
    /// The asker's account is suspended, deleted or no longer in the company.
    AccountVoid,
    /// The asker no longer holds what the class asks.
    PermissionLost,
    /// The file of the run is gone.
    FileGone,
}

impl ExportRefusal {
    /// A word for the trail, which says why and nothing else.
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::NotAllowed => "not_allowed",
            Self::NotReady => "not_ready",
            Self::PurposeRequired => "purpose_required",
            Self::PurposeTooLong => "purpose_too_long",
            Self::OwnRequest => "own_request",
            Self::NotApprover => "not_approver",
            Self::AlreadyDecided => "already_decided",
            Self::NotRevocable => "not_revocable",
            Self::NotApproved => "not_approved",
            Self::Rejected => "rejected",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
            Self::Spent => "spent",
            Self::AccountVoid => "account_void",
            Self::PermissionLost => "permission_lost",
            Self::FileGone => "file_gone",
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::NotFound => "Laporan, run, atau ekspor tidak ditemukan.",
            Self::NotAllowed => "Anda tidak berhak mengekspor laporan ini.",
            Self::NotReady => "Run ini belum punya berkas yang dapat diekspor.",
            Self::PurposeRequired => "Isi keperluan ekspor.",
            Self::PurposeTooLong => "Keperluan paling banyak 200 karakter.",
            Self::OwnRequest => "Permintaan ekspor tidak dapat disetujui oleh pengajunya sendiri.",
            Self::NotApprover => "Anda tidak berhak memutuskan permintaan ekspor ini.",
            Self::AlreadyDecided => "Permintaan ini sudah diputuskan.",
            Self::NotRevocable => "Ekspor ini tidak dapat dicabut lagi.",
            Self::NotApproved => "Permintaan ekspor ini belum disetujui.",
            Self::Rejected => "Permintaan ekspor ini ditolak.",
            Self::Revoked => "Izin unduh ini sudah dicabut.",
            Self::Expired => "Persetujuan sudah kedaluwarsa. Ajukan lagi.",
            Self::Spent => "Berkas ini sudah diunduh. Izin unduh hanya berlaku sekali.",
            Self::AccountVoid => "Akun pengaju tidak aktif, jadi izin unduh tidak berlaku.",
            Self::PermissionLost => "Anda tidak lagi berhak mengekspor laporan ini.",
            Self::FileGone => "Berkas run sudah dibersihkan. Jalankan laporannya lagi.",
        }
    }
}
