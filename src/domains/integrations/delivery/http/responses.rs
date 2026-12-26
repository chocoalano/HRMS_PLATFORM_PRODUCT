//! What the integration pages are given.

use std::collections::HashMap;

use serde::Serialize;

use crate::domains::integrations::{
    Connection, DeadLetter, DeadLetterRefusal, Delivery, DeliveryStatus, Endpoint, Health, Incident, IncidentRefusal,
    MAX_BYTES, MAX_IDS, MAX_PATTERNS, MAX_SUBSCRIPTIONS, Masked, Phase, RECONCILIATION_REACH_DAYS, REPORTED_ROWS,
    ReaderSettings, ReconciliationRefusal, Run, SECRET_MAX, SECRET_MIN, SecretRefusal, Severity, Source, Subscription,
    SubscriptionRefusal, Targets, Tracked, UrlRefusal, WebhookDelivery, coverage, tenant_prefix, who,
};
use crate::shared::events::catalog::{EVENTS, superseded};
use crate::shared::tenancy::Tenant;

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
            status: delivery.status.as_str(),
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
    /// It names a variable that is not under the prefix of this organisation, and so cannot sign.
    pub secret_stale: bool,
}

impl SubscriptionView {
    /// The subscription as a page of the tenant whose variables begin with `prefix` sees it.
    pub fn of(subscription: &Subscription, prefix: &str) -> Self {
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
            secret_stale: subscription.secret_stale(prefix),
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
            "Pola `*` mengirim semua event, termasuk data pribadi dan data keuangan. Setujui dulu.",
        ),
        Refusal::BadSecret(SecretRefusal::Weak) => (
            422,
            "validation_failed",
            "Rahasia paling sedikit 24 dan paling banyak 200 karakter.",
        ),
        Refusal::BadSecret(SecretRefusal::EnvName) => (
            422,
            "validation_failed",
            "Nama variabel harus berawalan milik organisasi ini, seperti yang tampil di kolom isian.",
        ),
        Refusal::BadSecret(SecretRefusal::EnvMissing) => {
            (422, "validation_failed", "Variabel lingkungan itu belum diisi.")
        }
    }
}

/// An event a pattern can ask for, with how much it says about people.
#[derive(Serialize)]
pub struct CatalogEventView {
    pub name: &'static str,
    pub description: &'static str,
    pub class: &'static str,
    /// What to do about it, when a newer version replaces it.
    pub deprecated: Option<&'static str>,
}

pub fn catalog() -> Vec<CatalogEventView> {
    EVENTS
        .iter()
        .map(|event| CatalogEventView {
            name: event.name,
            description: event.description,
            class: event.class.as_str(),
            deprecated: event.deprecated.filter(|_| superseded(event.name)),
        })
        .collect()
}

/// What a subscription asks of its secret and its patterns, told with the page so that it is not guessed.
#[derive(Serialize)]
pub struct SecretRulesView {
    /// What the name of a variable begins with for this tenant: `HRMS_INTEGRATION_<TOKEN>_`.
    pub env_prefix: String,
    pub min_length: usize,
    pub max_length: usize,
    pub max_patterns: usize,
    pub max_subscriptions: u64,
}

impl SecretRulesView {
    pub fn of(tenant: &Tenant) -> Self {
        Self {
            env_prefix: tenant_prefix(&tenant.sso_tenant_id),
            min_length: SECRET_MIN,
            max_length: SECRET_MAX,
            max_patterns: MAX_PATTERNS,
            max_subscriptions: MAX_SUBSCRIPTIONS,
        }
    }
}

/// An item of the queue of what failed. Nothing of what was sent is in it, not even masked.
#[derive(Serialize)]
pub struct DeadLetterView {
    pub source: &'static str,
    pub id: u64,
    pub event: String,
    pub reference: String,
    pub target: Option<String>,
    pub attempts: u32,
    pub error: Option<String>,
    pub failed_at: String,
}

impl DeadLetterView {
    /// A webhook is known by the number of its subscription; the page is told the name instead.
    pub fn of(letter: &DeadLetter, subscriptions: &[Subscription]) -> Self {
        let target = match (letter.source, letter.target.as_deref()) {
            (Source::Webhook, Some(number)) => number
                .parse::<u64>()
                .ok()
                .and_then(|id| subscriptions.iter().find(|one| one.id == id))
                .map(|one| one.name.clone())
                .or_else(|| Some(format!("Langganan {number}"))),
            (_, target) => target.map(str::to_owned),
        };

        Self {
            source: letter.source.as_str(),
            id: letter.id,
            event: letter.event.clone(),
            reference: letter.reference.clone(),
            target,
            attempts: letter.attempts,
            error: letter.error.clone(),
            failed_at: letter.failed_at.to_string(),
        }
    }
}

/// One item of the queue with its content as the catalog allows it to be shown: the keys it promises,
/// and for those the value or that it is withheld. A key it does not promise is not here at all.
#[derive(Serialize)]
pub struct DeadLetterItemView {
    #[serde(flatten)]
    pub letter: DeadLetterView,
    pub content: serde_json::Value,
}

impl DeadLetterItemView {
    pub fn of(letter: &DeadLetter, masked: &Masked, subscriptions: &[Subscription]) -> Self {
        Self {
            letter: DeadLetterView::of(letter, subscriptions),
            content: masked.value().clone(),
        }
    }
}

/// What is told of a refusal of the queue: the status, and the words beside the field.
pub fn dead_letter_message(refusal: DeadLetterRefusal) -> &'static str {
    match refusal {
        DeadLetterRefusal::NotAllowed => "Anda tidak berhak mengelola antrean gagal.",
        DeadLetterRefusal::NotFailed => "Butir itu tidak ada lagi di antrean gagal.",
        DeadLetterRefusal::Inactive => "Aktifkan langganannya dulu.",
        DeadLetterRefusal::NoReason => "Isi alasan membuangnya.",
        DeadLetterRefusal::ReasonTooLong => "Alasan paling banyak 500 karakter.",
        DeadLetterRefusal::TooMany => "Paling banyak 100 butir sekali kirim.",
    }
}

#[derive(Serialize)]
pub struct LimitsView {
    pub max_ids: usize,
    pub max_bytes: usize,
    pub reported_rows: usize,
}

impl LimitsView {
    pub fn current() -> Self {
        Self {
            max_ids: MAX_IDS,
            max_bytes: MAX_BYTES,
            reported_rows: REPORTED_ROWS,
        }
    }
}

/// A subscription as a list of choices.
#[derive(Serialize)]
pub struct SubscriptionChoice {
    pub id: u64,
    pub name: String,
    pub active: bool,
}

impl From<&Subscription> for SubscriptionChoice {
    fn from(subscription: &Subscription) -> Self {
        Self {
            id: subscription.id,
            name: subscription.name.clone(),
            active: subscription.active,
        }
    }
}

/// The ids of a run shown at most this many per group; the count says how many there are.
const IDS_SHOWN: usize = 200;

/// A reconciliation run: what it found, in counts. The ids are shown for the one that is open.
#[derive(Serialize)]
pub struct RunView {
    pub id: u64,
    pub kind: &'static str,
    /// The name of the subscription a list was checked against.
    pub subscription: Option<String>,
    pub window_from: String,
    pub window_to: String,
    pub published: u32,
    pub received: Option<u32>,
    pub matched: u32,
    pub missing: u32,
    pub unknown: u32,
    pub duplicates: u32,
    pub orphans: u32,
    pub recreated: u32,
    pub redelivered: u32,
    pub redelivered_at: Option<String>,
    pub created_at: String,
    /// What the receiver lacks can be sent again: once, for a list, and while the subscription is on.
    pub can_redeliver: bool,
}

impl RunView {
    pub fn of(run: &Run, subscriptions: &[Subscription]) -> Self {
        let subscription = run
            .subscription_id
            .and_then(|id| subscriptions.iter().find(|one| one.id == id));

        Self {
            id: run.id,
            kind: run.kind.as_str(),
            subscription: subscription.map(|one| one.name.clone()),
            window_from: run.window.from.to_string(),
            window_to: run.window.to.to_string(),
            published: run.published,
            received: run.received,
            matched: run.matched,
            missing: run.missing,
            unknown: run.unknown,
            duplicates: run.duplicates,
            orphans: run.orphans,
            recreated: run.recreated,
            redelivered: run.redelivered,
            redelivered_at: run.redelivered_at.map(|at| at.to_string()),
            created_at: run.created_at.to_string(),
            can_redeliver: run.kind == crate::domains::integrations::Kind::List
                && run.redelivered_at.is_none()
                && run.missing > 0
                && subscription.is_some_and(|one| one.active),
        }
    }
}

#[derive(Serialize)]
pub struct RunDetail {
    #[serde(flatten)]
    pub run: RunView,
    pub missing_ids: Vec<String>,
    pub missing_total: usize,
    pub unknown_ids: Vec<String>,
    pub unknown_total: usize,
}

impl RunDetail {
    pub fn of(run: &Run, subscriptions: &[Subscription]) -> Self {
        Self {
            run: RunView::of(run, subscriptions),
            missing_ids: run.missing_ids.iter().take(IDS_SHOWN).cloned().collect(),
            missing_total: run.missing_ids.len(),
            unknown_ids: run.unknown_ids.iter().take(IDS_SHOWN).cloned().collect(),
            unknown_total: run.unknown_ids.len(),
        }
    }
}

pub fn reconciliation_message(refusal: &ReconciliationRefusal) -> String {
    use crate::domains::integrations::ListRefusal;

    match refusal {
        ReconciliationRefusal::NotAllowed => "Anda tidak berhak mengelola integrasi.".to_owned(),
        ReconciliationRefusal::UnknownSubscription => "Langganan itu tidak ada.".to_owned(),
        ReconciliationRefusal::UnknownRun => "Pemeriksaan itu tidak ada.".to_owned(),
        ReconciliationRefusal::Inactive => "Aktifkan langganannya dulu.".to_owned(),
        ReconciliationRefusal::BadWindow => "Tanggal akhir tidak boleh sebelum tanggal awal.".to_owned(),
        ReconciliationRefusal::BeyondRetention => format!(
            "Pemeriksaan internal hanya dapat mulai {RECONCILIATION_REACH_DAYS} hari ke belakang: pengiriman yang lebih lama sudah dibuang. Mulai lebih baru, atau periksa dengan daftar dari penerima."
        ),
        ReconciliationRefusal::WindowTooLarge => {
            format!("Rentang hari memuat lebih dari {MAX_IDS} event. Pilih rentang yang lebih pendek.")
        }
        ReconciliationRefusal::NotAListRun => "Hanya pemeriksaan dengan daftar yang dapat dikirim ulang.".to_owned(),
        ReconciliationRefusal::AlreadyRedelivered => {
            "Yang kurang sudah dikirim ulang untuk pemeriksaan ini.".to_owned()
        }
        ReconciliationRefusal::BadList(ListRefusal::TooLarge) => {
            format!("Berkas paling besar {} MB.", MAX_BYTES / (1024 * 1024))
        }
        ReconciliationRefusal::BadList(ListRefusal::Empty) => "Daftar tidak memuat satu ID pun.".to_owned(),
        ReconciliationRefusal::BadList(ListRefusal::TooMany) => format!("Daftar paling banyak {MAX_IDS} ID."),
        ReconciliationRefusal::BadList(ListRefusal::Unreadable(why)) => format!("Berkas tidak dapat dibaca: {why}"),
        ReconciliationRefusal::BadList(ListRefusal::Rows { total, shown }) => {
            let rows: Vec<String> = shown
                .iter()
                .map(|bad| {
                    let why = match bad.problem {
                        crate::domains::integrations::Problem::NotUuid => "bukan ID event (UUID)",
                        crate::domains::integrations::Problem::ExtraColumns => "ada kolom lain yang terisi",
                    };

                    format!("baris {}: {why}", bad.row)
                })
                .collect();

            format!(
                "{total} baris salah, seluruh berkas ditolak ({}{}).",
                rows.join("; "),
                if *total > shown.len() { "; dan seterusnya" } else { "" }
            )
        }
    }
}

/// One connection: counts, times, and a verdict. Nothing that was sent or received.
#[derive(Serialize)]
pub struct ConnectionView {
    pub key: String,
    pub kind: &'static str,
    pub name: String,
    pub status: &'static str,
    pub oldest_waiting_seconds: Option<i64>,
    pub tried: u64,
    pub errors: u64,
    pub error_percent: Option<f64>,
    pub latency: Option<serde_json::Value>,
    pub last_success_at: Option<String>,
    pub freshness_seconds: Option<i64>,
    pub known: Vec<serde_json::Value>,
}

impl From<&Connection> for ConnectionView {
    fn from(connection: &Connection) -> Self {
        Self {
            key: connection.key.clone(),
            kind: connection.kind.as_str(),
            name: connection.name.clone(),
            status: connection.status.as_str(),
            oldest_waiting_seconds: connection.oldest_waiting_seconds,
            tried: connection.tried,
            errors: connection.errors,
            error_percent: connection.error_percent,
            latency: connection
                .latency
                .map(|latency| serde_json::json!({ "p50_ms": latency.p50_ms, "p95_ms": latency.p95_ms })),
            last_success_at: connection.last_success_at.map(|at| at.to_string()),
            freshness_seconds: connection.freshness_seconds,
            known: connection
                .known
                .iter()
                .map(|known| serde_json::json!({ "label": known.label, "count": known.count }))
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct HealthView {
    pub at: String,
    pub worst: &'static str,
    pub connections: Vec<ConnectionView>,
}

impl From<&Health> for HealthView {
    fn from(health: &Health) -> Self {
        Self {
            at: health.at.to_string(),
            worst: health.worst().as_str(),
            connections: health.connections.iter().map(ConnectionView::from).collect(),
        }
    }
}

/// One half of the clock of the service level.
#[derive(Serialize)]
pub struct PhaseView {
    pub target_minutes: u32,
    pub due_at: String,
    pub done_at: Option<String>,
    pub breached: bool,
    pub overrun: bool,
}

impl From<&Phase> for PhaseView {
    fn from(phase: &Phase) -> Self {
        Self {
            target_minutes: phase.target_minutes,
            due_at: phase.due_at.to_string(),
            done_at: phase.done_at.map(|at| at.to_string()),
            breached: phase.breached,
            overrun: phase.overrun(),
        }
    }
}

#[derive(Serialize)]
pub struct ClockView {
    pub respond: Option<PhaseView>,
    pub restore: Option<PhaseView>,
}

/// An incident as it is read, with who answered for it by name.
#[derive(Serialize)]
pub struct IncidentView {
    pub id: u64,
    pub kind: &'static str,
    pub severity: &'static str,
    pub title: String,
    pub reference: Option<serde_json::Value>,
    pub status: &'static str,
    /// The system opened it, not a person.
    pub automatic: bool,
    /// By name, never by the platform's number; a fixed sentence when the account is gone.
    pub opened_by: Option<String>,
    pub opened_at: String,
    pub responded_by: Option<String>,
    pub responded_at: Option<String>,
    pub mitigated_at: Option<String>,
    pub mitigation: Option<String>,
    pub resolved_at: Option<String>,
    pub resolved_by: Option<String>,
    pub resolution: Option<String>,
    pub clock: ClockView,
}

impl IncidentView {
    pub fn of(tracked: &Tracked, names: &HashMap<String, String>) -> Self {
        let incident: &Incident = &tracked.incident;

        Self {
            id: incident.id,
            kind: incident.kind.as_str(),
            severity: incident.severity.as_str(),
            title: incident.title.clone(),
            reference: incident
                .reference
                .as_ref()
                .map(|reference| serde_json::json!({ "kind": reference.kind.as_str(), "id": reference.id })),
            status: incident.status.as_str(),
            automatic: incident.opened_by_sub.is_none(),
            opened_by: who(incident.opened_by_sub.as_deref(), names),
            opened_at: incident.opened_at.to_string(),
            responded_by: who(incident.responded_by_sub.as_deref(), names),
            responded_at: incident.responded_at.map(|at| at.to_string()),
            mitigated_at: incident.mitigated_at.map(|at| at.to_string()),
            mitigation: incident.mitigation.clone(),
            resolved_at: incident.resolved_at.map(|at| at.to_string()),
            resolved_by: who(incident.resolved_by_sub.as_deref(), names),
            resolution: incident.resolution.clone(),
            clock: ClockView {
                respond: tracked.clock.respond.as_ref().map(PhaseView::from),
                restore: tracked.clock.restore.as_ref().map(PhaseView::from),
            },
        }
    }
}

/// What the client agreed to for a severity.
#[derive(Serialize)]
pub struct SlaTargetView {
    pub severity: &'static str,
    pub respond_minutes: Option<u32>,
    pub restore_minutes: Option<u32>,
}

impl SlaTargetView {
    pub fn of(severity: Severity, targets: &Targets) -> Self {
        Self {
            severity: severity.as_str(),
            respond_minutes: targets.respond_minutes,
            restore_minutes: targets.restore_minutes,
        }
    }
}

pub fn incident_message(refusal: IncidentRefusal) -> &'static str {
    match refusal {
        IncidentRefusal::NotAllowed => "Anda tidak berhak mengelola insiden.",
        IncidentRefusal::UnknownIncident => "Insiden itu tidak ada.",
        IncidentRefusal::BadTitle => "Isi judul insiden, paling banyak 200 karakter.",
        IncidentRefusal::BadNote => "Isi catatannya, paling banyak 500 karakter.",
        IncidentRefusal::BadReference => "Nomor rujukan tidak sah.",
        IncidentRefusal::WrongState => "Insiden itu sudah berpindah keadaan. Muat ulang halaman.",
        IncidentRefusal::BadTarget => "Isi menit antara 1 dan 525.600, atau kosongkan.",
    }
}
