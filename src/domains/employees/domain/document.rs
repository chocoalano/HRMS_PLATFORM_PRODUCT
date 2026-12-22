//! An employee's papers.

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Ktp,
    Npwp,
    /// Kartu keluarga.
    Kk,
    Contract,
    Sp1,
    Sp2,
    Sp3,
    Kitas,
    Passport,
    /// Daftar riwayat hidup, as it came with their application.
    Cv,
}

impl DocumentKind {
    /// Keep in step with `documentKindLabels` on the pages.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ktp => "KTP",
            Self::Npwp => "NPWP",
            Self::Kk => "Kartu keluarga",
            Self::Contract => "Kontrak kerja",
            Self::Sp1 => "Surat peringatan 1",
            Self::Sp2 => "Surat peringatan 2",
            Self::Sp3 => "Surat peringatan 3",
            Self::Kitas => "KITAS",
            Self::Passport => "Paspor",
            Self::Cv => "Daftar riwayat hidup",
        }
    }
}

/// What is said of a file, and where it is kept.
#[derive(Clone, Debug)]
pub struct DocumentDetails {
    pub kind: DocumentKind,
    /// The name it was uploaded under.
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
    pub path: String,
    pub expires_on: Option<Date>,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub id: u64,
    pub employee_id: u64,
    pub details: DocumentDetails,
}
