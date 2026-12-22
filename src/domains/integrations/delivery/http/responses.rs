//! What the integration pages are given.

use serde::Serialize;

use crate::domains::integrations::{
    Delivery, DeliveryStatus, Endpoint, ReaderSettings, SecretRefusal, Subscription, SubscriptionRefusal, UrlRefusal,
    WebhookDelivery, coverage,
};

#[derive(Serialize)]
pub struct EndpointView {
    pub url: String,
    pub active: bool,
    /// That a secret is kept. It is never given back.
    pub has_secret: bool,
    pub last_test_at: Option<String>,
    pub last_test_status: Option<i32>,
}

impl From<Endpoint> for EndpointView {
    fn from(endpoint: Endpoint) -> Self {
        Self {
            url: endpoint.url,
            active: endpoint.active,
            has_secret: true,
            last_test_at: endpoint.last_test_at.map(|at| at.to_string()),
            last_test_status: endpoint.last_test_status,
        }
    }
}

#[derive(Serialize)]
pub struct DeliveryView {
    pub id: u64,
    pub event: String,
    pub key: String,
    pub subject: String,
    pub status: &'static str,
    pub attempts: u32,
    pub resends: u32,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub last_attempt_at: Option<String>,
    pub next_attempt_at: Option<String>,
    pub accepted_at: Option<String>,
    pub failed_at: Option<String>,
    pub created_at: String,
}

impl From<&Delivery> for DeliveryView {
    fn from(delivery: &Delivery) -> Self {
        let pending = delivery.status == DeliveryStatus::Pending;

        Self {
            id: delivery.id,
            event: delivery.event_name.clone(),
            key: delivery.idempotency_key.clone(),
            subject: delivery.subject.clone(),
            // The page has no word for a discarded one until K19: to it, it is called off.
            status: match delivery.status {
                DeliveryStatus::Discarded => DeliveryStatus::Cancelled,
                status => status,
            }
            .as_str(),
            attempts: delivery.attempts,
            resends: delivery.resends,
            last_status: delivery.last_status,
            last_error: delivery.last_error.clone(),
            last_attempt_at: delivery.last_attempt_at.map(|at| at.to_string()),
            next_attempt_at: delivery.next_attempt_at.filter(|_| pending).map(|at| at.to_string()),
            accepted_at: delivery.accepted_at.map(|at| at.to_string()),
            failed_at: delivery.failed_at.map(|at| at.to_string()),
            created_at: delivery.created_at.to_string(),
        }
    }
}

#[derive(Serialize)]
pub struct ReaderView {
    pub enabled: bool,
    pub provider: &'static str,
    pub url: Option<String>,
    /// That a secret is kept. It is never given back.
    pub has_secret: bool,
    pub sandbox: &'static str,
    pub declared_at: Option<String>,
    pub declaration_version: Option<String>,
}

impl From<ReaderSettings> for ReaderView {
    fn from(settings: ReaderSettings) -> Self {
        Self {
            enabled: settings.enabled,
            provider: settings.provider.as_str(),
            url: settings.url,
            has_secret: settings.has_secret,
            sandbox: settings.sandbox.as_str(),
            declared_at: settings.declared_at.map(|at| at.to_string()),
            declaration_version: settings.declaration_version,
        }
    }
}

/// A subscription as a page may know it: of a sealed secret only that there is one.
#[derive(Serialize)]
pub struct SubscriptionView {
    pub id: u64,
    pub name: String,
    pub url: String,
    pub patterns: Vec<String>,
    pub secret_kind: String,
    /// `env:NAME` for a variable; nothing for a sealed secret.
    pub secret_reference: Option<String>,
    pub active: bool,
    pub failures: u32,
    pub rotated_at: Option<String>,
    pub created_at: String,
    /// The data classes the patterns send away, so that a person can be warned.
    pub data_classes: Vec<&'static str>,
    /// Events among them that carry what a person wrote.
    pub free_text_events: Vec<&'static str>,
}

impl From<&Subscription> for SubscriptionView {
    fn from(subscription: &Subscription) -> Self {
        let covered = coverage(&subscription.patterns);

        Self {
            id: subscription.id,
            name: subscription.name.clone(),
            url: subscription.url.clone(),
            patterns: subscription.patterns.clone(),
            secret_kind: subscription.secret_kind.clone(),
            secret_reference: subscription.secret_reference.clone(),
            active: subscription.active,
            failures: subscription.failures,
            rotated_at: subscription.rotated_at.map(|at| at.to_string()),
            created_at: subscription.created_at.to_string(),
            data_classes: covered.classes,
            free_text_events: covered.free_text,
        }
    }
}

/// A webhook delivery, without its body.
#[derive(Serialize)]
pub struct WebhookDeliveryView {
    pub id: u64,
    pub event_id: String,
    pub event: String,
    pub status: &'static str,
    pub attempts: u32,
    pub resends: u32,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub last_latency_ms: Option<i32>,
    pub next_attempt_at: Option<String>,
    pub accepted_at: Option<String>,
    pub failed_at: Option<String>,
    pub created_at: String,
}

impl From<&WebhookDelivery> for WebhookDeliveryView {
    fn from(delivery: &WebhookDelivery) -> Self {
        Self {
            id: delivery.id,
            event_id: delivery.event_id.clone(),
            event: delivery.event_name.clone(),
            status: delivery.status.as_str(),
            attempts: delivery.attempts,
            resends: delivery.resends,
            last_status: delivery.last_status,
            last_error: delivery.last_error.clone(),
            last_latency_ms: delivery.last_latency_ms,
            next_attempt_at: delivery.next_attempt_at.map(|at| at.to_string()),
            accepted_at: delivery.accepted_at.map(|at| at.to_string()),
            failed_at: delivery.failed_at.map(|at| at.to_string()),
            created_at: delivery.created_at.to_string(),
        }
    }
}

/// The status, code and message a refusal of the webhook use cases is answered with.
pub fn subscription_status(refusal: SubscriptionRefusal) -> (u16, &'static str, &'static str) {
    use SubscriptionRefusal as Refusal;

    match refusal {
        Refusal::NotAllowed => (403, "forbidden", "Anda tidak berhak mengatur langganan."),
        Refusal::UnknownSubscription => (404, "not_found", "Langganan itu tidak ada."),
        Refusal::UnknownDelivery => (404, "not_found", "Pengiriman itu tidak ada."),
        Refusal::NotFailed => (
            409,
            "not_failed",
            "Hanya pengiriman yang gagal yang bisa dikirim ulang.",
        ),
        Refusal::Inactive => (409, "inactive", "Aktifkan langganan itu dulu."),
        Refusal::TooMany => (409, "too_many", "Paling banyak 20 langganan."),
        Refusal::BadName => (
            422,
            "validation_failed",
            "Isi nama langganan, paling banyak 120 karakter.",
        ),
        Refusal::BadUrl(UrlRefusal::Malformed) => (422, "validation_failed", "Alamat tidak valid."),
        Refusal::BadUrl(UrlRefusal::Scheme) => (
            422,
            "validation_failed",
            "Pakai alamat https. HTTP hanya untuk localhost saat pengembangan.",
        ),
        Refusal::BadUrl(UrlRefusal::Credentials) => (
            422,
            "validation_failed",
            "Jangan menaruh nama pengguna dan kata sandi di alamat.",
        ),
        Refusal::BadUrl(UrlRefusal::Internal) => (
            422,
            "validation_failed",
            "Alamat itu mengarah ke jaringan internal dan tidak diizinkan.",
        ),
        Refusal::BadPattern => (
            422,
            "validation_failed",
            "Pola harus `*`, nama event yang ada, atau `hrms.<domain>.*`; paling banyak 20.",
        ),
        Refusal::UnconfirmedEverything => (
            422,
            "confirmation_required",
            "Pola `*` mengirim semua event, termasuk data pribadi, data keuangan, dan alasan bebas. Setujui dulu.",
        ),
        Refusal::BadSecret(SecretRefusal::Weak) => (
            422,
            "validation_failed",
            "Rahasia paling sedikit 24 dan paling banyak 200 karakter.",
        ),
        Refusal::BadSecret(SecretRefusal::EnvName) => (
            422,
            "validation_failed",
            "Variabel lingkungan harus berawalan HRMS_INTEGRATION_.",
        ),
        Refusal::BadSecret(SecretRefusal::EnvMissing) => {
            (422, "validation_failed", "Variabel lingkungan itu belum diisi.")
        }
    }
}
