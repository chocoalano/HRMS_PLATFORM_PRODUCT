//! What tells faces apart, as the environment configures it: nothing, a stand-in for development,
//! or a service reached over HTTP.
//!
//! The HTTP service is asked two things, both with `Authorization: Bearer <key>`:
//!
//! - `POST {url}/enroll` with `{"image": "<base64>"}` answers `{"handle": "..."}` or
//!   `{"embedding": [..]}`.
//! - `POST {url}/verify` with `{"image": "<base64>", "handle": "..."}` or `{"embedding": [..]}`
//!   answers `{"similarity": 0..1, "live": true | false | null}`.
//!
//! Both answer `422` with `{"error": "no_face"}` when the photo has no face to read.

use crate::domains::attendance::domain::{
    BiometricVerificationProvider, FaceCheck, FaceFault, FaceReference, Liveness,
};
use laravel::config::Section;
use laravel::config::app::Environment;

/// Which provider, and how to reach it.
#[derive(Clone, Section)]
pub struct BiometricsConfig {
    /// `none`, `stub` or `http`.
    #[env("BIOMETRIC_PROVIDER", default = "none")]
    pub provider: String,
    #[env("BIOMETRIC_HTTP_URL", default = "")]
    pub url: String,
    #[env("BIOMETRIC_HTTP_KEY", default = "")]
    pub key: String,
}

#[derive(Debug, thiserror::Error)]
pub enum BiometricsError {
    #[error("`BIOMETRIC_PROVIDER` is `none`, `stub` or `http`")]
    Unknown,
    #[error("`BIOMETRIC_PROVIDER=stub` recognises no face, so it is not allowed in production")]
    StubInProduction,
    #[error("`BIOMETRIC_PROVIDER=http` needs `BIOMETRIC_HTTP_URL`, and in production an https one")]
    NoAddress,
}

impl BiometricsConfig {
    pub fn check_for(&self, environment: &Environment) -> Result<(), BiometricsError> {
        match self.provider.as_str() {
            "none" => Ok(()),
            "stub" if environment.is_production() => Err(BiometricsError::StubInProduction),
            "stub" => Ok(()),
            "http" => {
                let https = self.url.starts_with("https://");
                if self.url.is_empty() || (environment.is_production() && !https) {
                    return Err(BiometricsError::NoAddress);
                }

                Ok(())
            }
            _ => Err(BiometricsError::Unknown),
        }
    }
}

/// Reads the configuration at each call, so that a change of environment is the whole of a change.
pub struct ConfiguredBiometrics;

impl BiometricVerificationProvider for ConfiguredBiometrics {
    fn name(&self) -> &'static str {
        match laravel::config().section::<BiometricsConfig>().provider.as_str() {
            "stub" => "stub",
            "http" => "http",
            _ => "none",
        }
    }

    fn present(&self) -> bool {
        self.name() != "none"
    }

    async fn enroll(&self, photo: &[u8]) -> Result<FaceReference, FaceFault> {
        match self.name() {
            "stub" => stub::enroll(photo),
            "http" => remote::enroll(photo).await,
            _ => Err(FaceFault::Unavailable),
        }
    }

    async fn check(&self, photo: &[u8], reference: &FaceReference) -> Result<FaceCheck, FaceFault> {
        match self.name() {
            "stub" => stub::check(photo, reference),
            "http" => remote::check(photo, reference).await,
            _ => Err(FaceFault::Unavailable),
        }
    }
}

/// A stand-in that knows only whether two photos are the same file. A photo that holds `NOFACE`
/// has no face, and one that holds `SPOOF` is a picture of a picture.
mod stub {
    use sha2::{Digest, Sha256};

    use super::{FaceCheck, FaceFault, FaceReference, Liveness};

    fn holds(photo: &[u8], marker: &[u8]) -> bool {
        photo.windows(marker.len()).any(|part| part == marker)
    }

    fn numbers(photo: &[u8]) -> Vec<f64> {
        Sha256::digest(photo)
            .iter()
            .map(|byte| f64::from(*byte) / 255.0)
            .collect()
    }

    pub fn enroll(photo: &[u8]) -> Result<FaceReference, FaceFault> {
        if holds(photo, b"NOFACE") {
            return Err(FaceFault::NoFace);
        }

        Ok(FaceReference::Embedding { values: numbers(photo) })
    }

    pub fn check(photo: &[u8], reference: &FaceReference) -> Result<FaceCheck, FaceFault> {
        if holds(photo, b"NOFACE") {
            return Err(FaceFault::NoFace);
        }
        let FaceReference::Embedding { values } = reference else {
            return Err(FaceFault::Unavailable);
        };
        // Numbers that were written down and read again may differ in the last digit.
        let same = values.len() == 32
            && values
                .iter()
                .zip(numbers(photo))
                .all(|(kept, now)| (kept - now).abs() < 1e-9);

        Ok(FaceCheck {
            similarity: if same { 1.0 } else { 0.0 },
            liveness: if holds(photo, b"SPOOF") {
                Liveness::Spoof
            } else {
                Liveness::Live
            },
        })
    }
}

mod remote {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use laravel::http::client;
    use laravel::time::ToSpan;
    use serde::Deserialize;
    use serde_json::{Value, json};

    use super::{BiometricsConfig, FaceCheck, FaceFault, FaceReference, Liveness};

    #[derive(Deserialize)]
    struct Enrolled {
        handle: Option<String>,
        embedding: Option<Vec<f64>>,
    }

    #[derive(Deserialize)]
    struct Verified {
        similarity: f64,
        live: Option<bool>,
    }

    async fn call(path: &str, body: Value) -> Result<Value, FaceFault> {
        let config = laravel::config();
        let settings = config.section::<BiometricsConfig>();
        let answer = client::post(format!("{}/{path}", settings.url.trim_end_matches('/')))
            .token(&settings.key)
            .timeout(8.seconds())
            .json(body)
            .await
            .map_err(|_| FaceFault::Unavailable)?;
        if answer.status() == 422 {
            let no_face = answer.json::<Value>().is_ok_and(|body| body["error"] == "no_face");

            return Err(if no_face {
                FaceFault::NoFace
            } else {
                FaceFault::Unavailable
            });
        }
        if !answer.successful() {
            return Err(FaceFault::Unavailable);
        }

        answer.json().map_err(|_| FaceFault::Unavailable)
    }

    fn pointer(reference: &FaceReference) -> Value {
        match reference {
            FaceReference::Handle { id } => json!({ "handle": id }),
            FaceReference::Embedding { values } => json!({ "embedding": values }),
        }
    }

    pub async fn enroll(photo: &[u8]) -> Result<FaceReference, FaceFault> {
        let answer = call("enroll", json!({ "image": STANDARD.encode(photo) })).await?;
        let enrolled: Enrolled = serde_json::from_value(answer).map_err(|_| FaceFault::Unavailable)?;

        match (enrolled.handle, enrolled.embedding) {
            (Some(id), _) => Ok(FaceReference::Handle { id }),
            (None, Some(values)) => Ok(FaceReference::Embedding { values }),
            (None, None) => Err(FaceFault::Unavailable),
        }
    }

    pub async fn check(photo: &[u8], reference: &FaceReference) -> Result<FaceCheck, FaceFault> {
        let mut body = pointer(reference);
        body["image"] = json!(STANDARD.encode(photo));
        let answer = call("verify", body).await?;
        let verified: Verified = serde_json::from_value(answer).map_err(|_| FaceFault::Unavailable)?;

        Ok(FaceCheck {
            similarity: verified.similarity.clamp(0.0, 1.0),
            liveness: match verified.live {
                Some(true) => Liveness::Live,
                Some(false) => Liveness::Spoof,
                None => Liveness::Unknown,
            },
        })
    }
}
