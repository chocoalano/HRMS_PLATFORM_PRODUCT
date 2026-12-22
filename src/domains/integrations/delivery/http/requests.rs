//! What the integration pages send.

use laravel::prelude::*;
use laravel::validation::ValidatesRequest;

use crate::domains::integrations::{
    EndpointCommand, IntegrationRefusal, ReaderCommand, ReaderProvider, SandboxReading, SubscriptionChange,
    SubscriptionDraft,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

/// The accounting endpoint. Without a secret, the one saved stays.
#[laravel::input]
pub struct EndpointForm {
    #[validate(
        required.message("Isi alamat penerima."),
        max_length(500).message("Alamat paling banyak :max karakter."),
        label = "Alamat"
    )]
    pub url: String,
    #[validate(max_length(200).message("Rahasia paling banyak :max karakter."), label = "Rahasia penandatangan")]
    pub signing_secret: Option<String>,
    pub active: Option<bool>,
    pub tenant: Option<String>,
}

impl ValidatesRequest for EndpointForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

impl EndpointForm {
    pub fn command(self) -> EndpointCommand {
        EndpointCommand {
            url: self.url,
            signing_secret: self.signing_secret,
            active: self.active.unwrap_or(true),
        }
    }
}

/// Testing the endpoint, or sending a failed delivery again: nothing to say but who asks.
#[laravel::input]
pub struct ActionForm {
    pub tenant: Option<String>,
}

impl ValidatesRequest for ActionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

/// Where receipts are read. Without a secret, the one saved stays.
#[laravel::input]
pub struct ReaderForm {
    pub enabled: Option<bool>,
    #[validate(required.message("Pilih penyedia."), max_length(12).message("Penyedia tidak valid."), label = "Penyedia")]
    pub provider: String,
    #[validate(max_length(500).message("Alamat paling banyak :max karakter."), label = "Alamat")]
    pub url: Option<String>,
    #[validate(max_length(200).message("Rahasia paling banyak :max karakter."), label = "Rahasia penandatangan")]
    pub secret: Option<String>,
    #[validate(max_length(10).message("Jawaban uji tidak valid."), label = "Jawaban uji")]
    pub sandbox: Option<String>,
    pub declared: Option<bool>,
    pub tenant: Option<String>,
}

impl ValidatesRequest for ReaderForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

impl ReaderForm {
    pub fn command(self) -> Result<ReaderCommand, IntegrationRefusal> {
        let provider = match self.provider.trim() {
            "sandbox" => ReaderProvider::Sandbox,
            "http_v1" => ReaderProvider::HttpV1,
            _ => return Err(IntegrationRefusal::BadProvider),
        };
        let sandbox = match self.sandbox.as_deref().map(str::trim) {
            None | Some("" | "read") => SandboxReading::Read,
            Some("empty") => SandboxReading::Empty,
            Some("failed") => SandboxReading::Failed,
            Some(_) => return Err(IntegrationRefusal::BadProvider),
        };

        Ok(ReaderCommand {
            enabled: self.enabled.unwrap_or(false),
            provider,
            url: self.url,
            secret: self.secret,
            sandbox,
            declared: self.declared.unwrap_or(false),
        })
    }
}

/// A subscription as it is registered or changed. The secret is taken when it is registered alone.
#[laravel::input]
pub struct SubscriptionForm {
    #[validate(required.message("Isi nama langganan."), max_length(120).message("Nama paling banyak :max karakter."), label = "Nama")]
    pub name: String,
    #[validate(required.message("Isi alamat penerima."), max_length(500).message("Alamat paling banyak :max karakter."), label = "Alamat")]
    pub url: String,
    pub patterns: Vec<String>,
    #[validate(max_length(200).message("Rahasia paling banyak :max karakter."), label = "Rahasia penandatangan")]
    pub secret: Option<String>,
    /// That everything may leave, which `*` needs.
    pub everything: Option<bool>,
    pub tenant: Option<String>,
}

impl ValidatesRequest for SubscriptionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

impl SubscriptionForm {
    pub fn draft(self) -> SubscriptionDraft {
        SubscriptionDraft {
            name: self.name,
            url: self.url,
            patterns: self.patterns,
            everything: self.everything.unwrap_or(false),
            secret: self.secret.unwrap_or_default(),
        }
    }

    pub fn change(self) -> SubscriptionChange {
        SubscriptionChange {
            name: self.name,
            url: self.url,
            patterns: self.patterns,
            everything: self.everything.unwrap_or(false),
        }
    }
}

/// The new secret of a subscription.
#[laravel::input]
pub struct SubscriptionSecretForm {
    #[validate(required.message("Isi rahasia baru."), max_length(200).message("Rahasia paling banyak :max karakter."), label = "Rahasia penandatangan")]
    pub secret: String,
    pub tenant: Option<String>,
}

impl ValidatesRequest for SubscriptionSecretForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}
