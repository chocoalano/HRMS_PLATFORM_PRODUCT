//! Stands where a signature provider will: it takes a letter and gives it a reference, and the
//! employee signs on a page of this application. It is not a certified electronic signature.

use laravel::config::Section;
use laravel::str;

use crate::domains::employees::application::ports::SignatureProvider;

pub struct SimulatedSignatures;

impl SignatureProvider for SimulatedSignatures {
    fn name(&self) -> &'static str {
        "simulasi"
    }

    async fn send(&self, _title: &str, _letter: &str) -> laravel::Result<String> {
        Ok(format!("sim-{}", str::uuid()))
    }
}

/// How the provider signs what it reports. Without a secret nothing is taken from outside.
#[derive(Clone, Section)]
pub struct ESignWebhook {
    #[env("HRMS_ESIGN_WEBHOOK_SECRET", default = "")]
    pub secret: String,
}

#[derive(Debug, thiserror::Error)]
#[error("`HRMS_ESIGN_WEBHOOK_SECRET` needs 24 characters or more")]
pub struct WeakESignSecret;

impl ESignWebhook {
    pub fn check(&self) -> Result<(), WeakESignSecret> {
        if self.secret.is_empty() || self.secret.len() >= 24 {
            Ok(())
        } else {
            Err(WeakESignSecret)
        }
    }
}
