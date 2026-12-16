//! What the earned wage pages send.

use laravel::prelude::*;
use laravel::validation::ValidatesRequest;

use crate::domains::earned_wage::application::commands::{Drawing, Found, PolicyCommand};
use crate::domains::earned_wage::domain::{EarnedWageRefusal, FeeBearer, FeeKind, ProviderKind, Sandbox};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

macro_rules! managed {
    ($form:ty) => {
        impl ValidatesRequest for $form {
            async fn authorize(request: &Request) -> laravel::Result<bool> {
                Workspace::allows_company_wide(request, permission::EARNED_WAGE_MANAGE).await
            }
        }
    };
}

/// A withdrawal. The key is made by the page when it opens, so that the same form sent twice is one.
#[laravel::input]
pub struct WithdrawalForm {
    #[validate(
        required.message("Isi jumlah yang ingin ditarik."),
        between(1, 1_000_000_000_000).message("Jumlah harus lebih dari nol."),
        invalid = "Jumlah harus berupa angka bulat.",
        label = "Jumlah"
    )]
    pub amount: i64,
    #[validate(
        required.message("Muat ulang halaman, lalu ajukan lagi."),
        max_length(64).message("Kunci tidak valid."),
        invalid = "Kunci tidak valid.",
        label = "Kunci"
    )]
    pub client_key: String,
    pub tenant: Option<String>,
}

impl ValidatesRequest for WithdrawalForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl WithdrawalForm {
    pub fn command(self) -> Drawing {
        Drawing {
            amount: self.amount,
            client_key: self.client_key,
        }
    }
}

/// A withdrawal from a phone. The key that makes it one is the call's `Idempotency-Key`.
#[laravel::input]
pub struct ApiWithdrawalForm {
    #[validate(
        required.message("Isi jumlah yang ingin ditarik."),
        between(1, 1_000_000_000_000).message("Jumlah harus lebih dari nol."),
        invalid = "Jumlah harus berupa angka bulat.",
        label = "Jumlah"
    )]
    pub amount: i64,
    pub tenant: Option<String>,
}

impl ValidatesRequest for ApiWithdrawalForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// Agreeing to the terms of one version.
#[laravel::input]
pub struct ConsentForm {
    #[validate(required.message("Muat ulang halaman, lalu setujui lagi."), label = "Versi syarat")]
    pub terms_version: u32,
    pub tenant: Option<String>,
}

impl ValidatesRequest for ConsentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// The terms, the provider and the switch.
#[laravel::input]
pub struct PolicyForm {
    pub enabled: Option<bool>,
    #[validate(required.message("Pilih penyedia."), max_length(12).message("Penyedia tidak valid."), invalid = "Penyedia harus berupa angka bulat.",
        label = "Penyedia")]
    pub provider: String,
    #[validate(max_length(500).message("Alamat paling banyak :max karakter."), label = "Alamat penyedia")]
    pub provider_url: Option<String>,
    #[validate(max_length(200).message("Rahasia paling banyak :max karakter."), label = "Rahasia penyedia")]
    pub secret: Option<String>,
    #[validate(max_length(10).message("Jawaban uji tidak valid."), label = "Jawaban uji")]
    pub sandbox: Option<String>,
    #[validate(
        required.message("Isi batas persen."),
        between(1, 100).message("Batas persen antara 1 dan 100."),
        label = "Batas upah terakumulasi"
    )]
    pub percent_cap: u8,
    #[validate(
        required.message("Isi jumlah minimum."),
        between(1, 1_000_000_000_000).message("Jumlah minimum harus lebih dari nol."),
        invalid = "Jumlah minimum harus berupa angka bulat.",
        label = "Jumlah minimum"
    )]
    pub min_amount: i64,
    #[validate(
        required.message("Isi jumlah maksimum."),
        between(1, 1_000_000_000_000).message("Jumlah maksimum harus lebih dari nol."),
        invalid = "Jumlah maksimum harus berupa angka bulat.",
        label = "Jumlah maksimum"
    )]
    pub max_amount: i64,
    #[validate(
        required.message("Isi batas penarikan per periode."),
        between(1, 20).message("Penarikan per periode antara 1 dan 20."),
        invalid = "Penarikan per periode harus berupa angka bulat.",
        label = "Penarikan per periode"
    )]
    pub max_per_period: u8,
    #[validate(
        required.message("Isi masa kerja minimal."),
        between(0, 120).message("Masa kerja antara 0 dan 120 bulan."),
        invalid = "Masa kerja minimal harus berupa angka bulat.",
        label = "Masa kerja minimal"
    )]
    pub min_service_months: u8,
    #[validate(required.message("Pilih jenis biaya."), max_length(8).message("Jenis biaya tidak valid."), invalid = "Jenis biaya harus berupa angka bulat.",
        label = "Jenis biaya")]
    pub fee_kind: String,
    #[validate(
        required.message("Isi nilai biaya."),
        between(0, 1_000_000).message("Nilai biaya antara 0 dan 1.000.000."),
        label = "Nilai biaya"
    )]
    pub fee_value: i64,
    #[validate(required.message("Pilih penanggung biaya."), max_length(8).message("Penanggung biaya tidak valid."), label = "Penanggung biaya")]
    pub fee_bearer: String,
    #[validate(max_length(2000).message("Syarat paling banyak :max karakter."), label = "Syarat tambahan")]
    pub terms_text: Option<String>,
    pub declared: Option<bool>,
    pub tenant: Option<String>,
}

managed!(PolicyForm);

impl PolicyForm {
    pub fn command(self) -> Result<PolicyCommand, EarnedWageRefusal> {
        let sandbox = match self.sandbox.as_deref().map(str::trim) {
            None | Some("") => Sandbox::Paid,
            Some(text) => Sandbox::parse(text).ok_or(EarnedWageRefusal::BadProvider)?,
        };

        Ok(PolicyCommand {
            enabled: self.enabled.unwrap_or(false),
            provider: ProviderKind::parse(self.provider.trim()).ok_or(EarnedWageRefusal::BadProvider)?,
            provider_url: self.provider_url,
            secret: self.secret,
            sandbox,
            percent_cap: self.percent_cap,
            min_amount: self.min_amount,
            max_amount: self.max_amount,
            max_per_period: self.max_per_period,
            min_service_months: self.min_service_months,
            fee_kind: FeeKind::parse(self.fee_kind.trim()).ok_or(EarnedWageRefusal::BadPolicy)?,
            fee_value: self.fee_value,
            fee_bearer: FeeBearer::parse(self.fee_bearer.trim()).ok_or(EarnedWageRefusal::BadPolicy)?,
            terms_text: self.terms_text.unwrap_or_default(),
            declared: self.declared.unwrap_or(false),
        })
    }
}

/// Asking the provider again how a payment stands: nothing to say but who asks.
#[laravel::input]
pub struct ActionForm {
    pub tenant: Option<String>,
}

managed!(ActionForm);

/// What finance found out about a payment that was not known.
#[laravel::input]
pub struct ConfirmationForm {
    #[validate(required.message("Pilih hasilnya."), max_length(10).message("Hasil tidak valid."), label = "Hasil")]
    pub found: String,
    #[validate(
        required.message("Tulis bagaimana Anda memastikannya."),
        max_length(500).message("Catatan paling banyak :max karakter."),
        label = "Catatan"
    )]
    pub note: String,
    pub tenant: Option<String>,
}

managed!(ConfirmationForm);

impl ConfirmationForm {
    pub fn found(&self) -> Option<Found> {
        match self.found.trim() {
            "paid" => Some(Found::Paid),
            "not_paid" => Some(Found::NotPaid),
            _ => None,
        }
    }
}

/// Closing a failed withdrawal in the queue, with a note.
#[laravel::input]
pub struct ClosureForm {
    #[validate(
        required.message("Tulis catatannya."),
        max_length(500).message("Catatan paling banyak :max karakter."),
        label = "Catatan"
    )]
    pub note: String,
    pub tenant: Option<String>,
}

managed!(ClosureForm);
