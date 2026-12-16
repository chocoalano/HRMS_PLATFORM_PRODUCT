//! Whether the face at a kiosk is the one that was enrolled. A provider says how alike two faces
//! are; what that is worth is decided here, so that changing providers changes no policy.

use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};

/// What a provider keeps of someone's face: the numbers it made of it, or its own handle for them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FaceReference {
    Embedding { values: Vec<f64> },
    Handle { id: String },
}

/// How a provider judged a photo against a reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceCheck {
    /// 0 for strangers to 1 for the same face.
    pub similarity: f64,
    pub liveness: Liveness,
}

/// Whether the photo is of a living face, or of a picture or a screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    Live,
    Spoof,
    /// The provider does not check, or would not say.
    Unknown,
}

/// Why a provider gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceFault {
    /// The photo has no face to read. Whoever took it can take it again.
    NoFace,
    /// There is no provider, or it cannot be reached.
    Unavailable,
}

/// Something that can tell faces apart. Implemented by what is configured: a local stand-in, or a
/// service reached over HTTP.
pub trait BiometricVerificationProvider: Send + Sync {
    /// What references made by it are kept under. A reference is compared only by its own provider.
    fn name(&self) -> &'static str;

    /// Whether there is a provider at all.
    fn present(&self) -> bool;

    fn enroll(&self, photo: &[u8]) -> impl Future<Output = Result<FaceReference, FaceFault>> + Send;

    fn check(
        &self,
        photo: &[u8],
        reference: &FaceReference,
    ) -> impl Future<Output = Result<FaceCheck, FaceFault>> + Send;
}

/// How alike a face has to be to count as the same.
pub const MATCH_AT: f64 = 0.80;

/// What a punch says of the face it was made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FaceStatus {
    /// The kiosk keeps the photo as evidence and does not compare it.
    NotChecked,
    Matched,
    Mismatch,
    Spoof,
    /// Nobody has enrolled this person's face.
    NoReference,
    /// The provider could not be asked.
    Unavailable,
}

impl FaceStatus {
    /// Whether someone has to look at the punch before it counts.
    pub const fn needs_review(self) -> bool {
        !matches!(self, Self::NotChecked | Self::Matched)
    }

    pub const fn words(self) -> &'static str {
        match self {
            Self::NotChecked => "Wajah tidak dicocokkan",
            Self::Matched => "Wajah cocok",
            Self::Mismatch => "Wajah tidak cocok",
            Self::Spoof => "Terdeteksi foto atau layar",
            Self::NoReference => "Wajah acuan belum didaftarkan",
            Self::Unavailable => "Pemeriksaan wajah tidak tersedia",
        }
    }
}

/// The face of a punch: what was concluded, and the score it rests on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceEvidence {
    pub status: FaceStatus,
    pub similarity: Option<f64>,
}

impl FaceEvidence {
    pub const fn of(status: FaceStatus) -> Self {
        Self {
            status,
            similarity: None,
        }
    }
}

/// What a provider's answer comes to. A photo without a face is the one answer that stops the
/// punch, since taking another photo fixes it; any other trouble is kept for someone to see.
pub fn assess(answer: Result<FaceCheck, FaceFault>) -> Result<FaceEvidence, FaceFault> {
    match answer {
        Err(FaceFault::NoFace) => Err(FaceFault::NoFace),
        Err(FaceFault::Unavailable) => Ok(FaceEvidence::of(FaceStatus::Unavailable)),
        Ok(check) => {
            let status = if check.liveness == Liveness::Spoof {
                FaceStatus::Spoof
            } else if check.similarity >= MATCH_AT {
                FaceStatus::Matched
            } else {
                FaceStatus::Mismatch
            };

            Ok(FaceEvidence {
                status,
                similarity: Some(check.similarity),
            })
        }
    }
}

/// Whether the kiosk compares faces or only keeps them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FacePolicy {
    #[default]
    Photo,
    Verify,
}
