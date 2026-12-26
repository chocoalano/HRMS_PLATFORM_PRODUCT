//! What the integration pages send.

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{ValidatesRequest, invalid};

use crate::domains::integrations::{
    EndpointCommand, IncidentDraft, IntegrationRefusal, ReaderCommand, ReaderProvider, Reference, ReferenceKind,
    SandboxReading, Severity, SubscriptionChange, SubscriptionDraft, Targets,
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
#[serde(deny_unknown_fields)]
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

/// A subscription as it is registered or changed. The secret is taken when it is registered alone. A body
/// that names what only the server knows (the tenant, who made it, whether it is on) is refused whole.
#[laravel::input]
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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

/// Setting a failed item aside: the reason is the point of it.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct DiscardForm {
    pub tenant: Option<String>,
    #[validate(
        required.message("Isi alasan membuangnya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for DiscardForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

/// The numbers of several items of one source, to be sent again together.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ResendManyForm {
    pub tenant: Option<String>,
    pub items: Vec<u64>,
}

impl ValidatesRequest for ResendManyForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

/// Checks what was published against what a receiver got. Without a list, it is the internal check; with
/// one, it is the list of a receiver, for one subscription, over the days given.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct ReconciliationForm {
    pub tenant: Option<String>,
    #[validate(required.message("Pilih jenis pemeriksaan."), one_of("internal", "list"), label = "Jenis")]
    pub kind: String,
    pub subscription: Option<u64>,
    #[validate(
        required.message("Pilih tanggal awal."),
        invalid = "Tanggal awal tidak valid.",
        label = "Dari tanggal"
    )]
    pub from: Date,
    #[validate(
        required.message("Pilih tanggal akhir."),
        invalid = "Tanggal akhir tidak valid.",
        label = "Sampai tanggal"
    )]
    pub to: Date,
    #[validate(
        extensions("csv", "xlsx", "xls").message("Berkas harus .csv, .xlsx, atau .xls."),
        max_kilobytes(5120).message("Berkas paling besar 5 MB."),
        invalid = "Pilih berkas daftar ID.",
        label = "Daftar ID event"
    )]
    pub file: Option<UploadedFile>,
}

impl ValidatesRequest for ReconciliationForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

impl ReconciliationForm {
    pub fn is_list(&self) -> bool {
        self.kind == "list"
    }

    /// The days are the company's days: the window starts when the first begins and ends when the last does.
    pub fn window(&self) -> laravel::Result<(laravel::time::Timestamp, laravel::time::Timestamp)> {
        use crate::shared::tenancy::zone;

        let end = match self.to.tomorrow() {
            Ok(day) => day,
            Err(_) => invalid!(to => "Tanggal akhir tidak valid."),
        };
        let at = |day: Date| zone::zone().instant(day.at(0, 0, 0, 0)).ok();
        let (Some(from), Some(to)) = (at(self.from), at(end)) else {
            invalid!(from => "Tanggal tidak valid.");
        };

        Ok((from, to))
    }
}

/// An incident as it is opened: how bad, what, and what it points at.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct IncidentForm {
    pub tenant: Option<String>,
    #[validate(required.message("Pilih tingkatnya."), one_of("S1", "S2", "S3", "S4"), label = "Tingkat")]
    pub severity: String,
    #[validate(
        required.message("Isi judul insiden."),
        max_length(200).message("Judul paling banyak :max karakter."),
        label = "Judul"
    )]
    pub title: String,
    #[validate(one_of("delivery", "event", "run", "subscription"), label = "Jenis rujukan")]
    pub reference_kind: Option<String>,
    #[validate(max_length(64).message("Nomor rujukan paling banyak :max karakter."), label = "Nomor rujukan")]
    pub reference_id: Option<String>,
}

impl ValidatesRequest for IncidentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

impl IncidentForm {
    pub fn draft(self) -> laravel::Result<IncidentDraft> {
        let severity = Severity::parse(&self.severity);
        let reference = match (
            self.reference_kind.as_deref().and_then(ReferenceKind::parse),
            self.reference_id,
        ) {
            (Some(kind), Some(id)) => Some(Reference { kind, id }),
            (Some(_), None) => invalid!(reference_id => "Isi nomor rujukannya."),
            (None, Some(_)) => invalid!(reference_kind => "Pilih jenis rujukannya."),
            (None, None) => None,
        };
        let Some(severity) = severity else {
            invalid!(severity => "Pilih tingkatnya.");
        };

        Ok(IncidentDraft {
            severity,
            title: self.title,
            reference,
        })
    }
}

/// What was done to hold an incident back, or what ended it: a note, which is not left out.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct IncidentNoteForm {
    pub tenant: Option<String>,
    #[validate(
        required.message("Isi catatannya."),
        max_length(500).message("Catatan paling banyak :max karakter."),
        label = "Catatan"
    )]
    pub note: String,
}

impl ValidatesRequest for IncidentNoteForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

/// What the client agreed to for a severity. Left out, a target is none.
#[laravel::input]
#[serde(deny_unknown_fields)]
pub struct SlaTargetForm {
    pub tenant: Option<String>,
    pub respond_minutes: Option<u32>,
    pub restore_minutes: Option<u32>,
}

impl ValidatesRequest for SlaTargetForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::INTEGRATIONS_MANAGE).await
    }
}

impl SlaTargetForm {
    pub fn targets(&self) -> Targets {
        Targets {
            respond_minutes: self.respond_minutes,
            restore_minutes: self.restore_minutes,
        }
    }
}

/// What the page of the queue is asked for: one source, or all of them.
#[laravel::query]
pub struct DeadLetterQuery {
    pub source: Option<String>,
}
