//! What the cash advance pages send.

use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::cash_advance::application::commands::{Asking, Disbursing};
use crate::domains::cash_advance::domain::Policy;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

/// Whoever keeps the books of advances: HR's manager, or finance.
pub async fn keeps(request: &Request) -> laravel::Result<bool> {
    let workspace = request.extension::<Workspace>().or_abort(500)?;
    let held = if workspace.can_company_wide(permission::CASH_ADVANCE_MANAGE).await? {
        permission::CASH_ADVANCE_MANAGE
    } else {
        permission::PAYROLL_MANAGE
    };

    Workspace::allows_company_wide(request, held).await
}

#[laravel::input]
pub struct AdvanceForm {
    #[validate(
        required.message("Isi jumlah kasbonnya."),
        between(1, 1_000_000_000_000).message("Jumlah harus lebih dari nol."),
        invalid = "Jumlah harus berupa angka bulat.",
        label = "Jumlah"
    )]
    pub principal: i64,
    #[validate(
        required.message("Isi lama cicilannya."),
        between(1, 60).message("Lama cicilan antara 1 dan 60 bulan."),
        invalid = "Lama cicilan harus berupa angka bulat.",
        label = "Lama cicilan"
    )]
    pub tenor: u8,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        invalid = "Alasan tidak valid.",
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for AdvanceForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl AdvanceForm {
    pub fn command(self) -> Asking {
        Asking {
            principal: self.principal,
            tenor: self.tenor,
            reason: self.reason,
        }
    }
}

/// An answer to a request, from the inbox.
#[laravel::input]
pub struct DecisionForm {
    #[validate(required.message("Pilih setuju atau tolak."), label = "Keputusan")]
    pub approved: bool,
    /// The turn the answer is for, as the inbox showed it.
    #[validate(required.message("Muat ulang halaman, lalu putuskan lagi."), label = "Tingkat")]
    pub level: u8,
    #[validate(max_length(300).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for DecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        // Who may answer depends on the request, which the use case checks.
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

#[laravel::input]
pub struct Removal {
    pub tenant: Option<String>,
}

impl ValidatesRequest for Removal {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// Money handed over.
#[laravel::input]
pub struct DisbursementForm {
    #[validate(required.message("Isi tanggal pencairannya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub on: Date,
    #[validate(
        required.message("Isi nomor referensi pencairannya."),
        max_length(100).message("Referensi paling banyak :max karakter."),
        label = "Referensi"
    )]
    pub reference: String,
}

impl ValidatesRequest for DisbursementForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeps(request).await
    }
}

impl DisbursementForm {
    pub fn command(self) -> Disbursing {
        Disbursing {
            on: self.on,
            reference: self.reference,
        }
    }
}

/// The rest of an advance paid off at once.
#[laravel::input]
pub struct SettlementForm {
    #[validate(
        required.message("Isi nomor referensi pelunasannya."),
        max_length(100).message("Referensi paling banyak :max karakter."),
        label = "Referensi"
    )]
    pub reference: String,
}

impl ValidatesRequest for SettlementForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeps(request).await
    }
}

/// What becomes of an installment the pay could not carry.
#[laravel::input]
pub struct WaiverForm {
    #[validate(
        required.message("Tulis alasannya."),
        max_length(200).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for WaiverForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeps(request).await
    }
}

#[laravel::input]
pub struct PostponementForm {
    pub tenant: Option<String>,
}

impl ValidatesRequest for PostponementForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeps(request).await
    }
}

#[laravel::input]
pub struct PolicyForm {
    #[validate(between(1, 24).message("Batas antara 1 dan 24 kali gaji."), label = "Batas")]
    pub ceiling_months: u8,
    #[validate(between(1, 60).message("Lama cicilan antara 1 dan 60 bulan."), invalid = "Lama cicilan harus berupa angka bulat.",
        label = "Lama cicilan")]
    pub max_tenor: u8,
    #[validate(between(1, 5).message("Kasbon terbuka antara 1 dan 5."), invalid = "Kasbon terbuka harus berupa angka bulat.",
        label = "Kasbon terbuka")]
    pub max_open: u8,
    #[validate(between(0, 120).message("Masa kerja antara 0 dan 120 bulan."), invalid = "Masa kerja harus berupa angka bulat.",
        label = "Masa kerja")]
    pub min_service_months: u8,
    #[validate(between(1, 100).message("Potongan antara 1 dan 100 persen."), invalid = "Potongan harus berupa angka bulat.",
        label = "Potongan")]
    pub deduction_percent: u8,
    /// Flat yearly interest in basis points: 1200 is 12%. Without it, none.
    #[validate(between(0, 10_000).message("Bunga antara 0 dan 100 persen per tahun."), invalid = "Bunga harus berupa angka bulat.",
        label = "Bunga")]
    pub interest_bps_per_year: Option<u16>,
    #[validate(between(0, 10_000).message("Batas bunga antara 0 dan 100 persen per tahun."), invalid = "Batas bunga harus berupa angka bulat.",
        label = "Batas bunga")]
    pub max_interest_bps: Option<u16>,
}

impl ValidatesRequest for PolicyForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::CASH_ADVANCE_MANAGE).await
    }
}

impl PolicyForm {
    pub fn policy(&self) -> Policy {
        Policy {
            ceiling_months: self.ceiling_months,
            max_tenor: self.max_tenor,
            max_open: self.max_open,
            min_service_months: self.min_service_months,
            deduction_percent: self.deduction_percent,
            interest_bps_per_year: self.interest_bps_per_year.unwrap_or(0),
            max_interest_bps: self.max_interest_bps.unwrap_or(Policy::default().max_interest_bps),
        }
    }
}
