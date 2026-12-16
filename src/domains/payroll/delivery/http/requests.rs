//! What the payroll page sends.

use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::payroll::{Resolution, SalaryCommand};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

#[laravel::query]
pub struct MonthQuery {
    pub month: Option<String>,
}

#[laravel::query]
pub struct YearQuery {
    pub year: Option<i32>,
}

#[laravel::input]
pub struct SalaryForm {
    #[validate(required.message("Pilih karyawan."), invalid = "Karyawan tidak valid.",
        label = "Karyawan")]
    pub employee_id: u64,
    #[validate(required.message("Isi tanggal berlaku."), invalid = "Tanggal tidak valid.", label = "Berlaku")]
    pub effective_from: Date,
    #[validate(
        required.message("Isi gaji pokok."),
        between(0, 1_000_000_000_000_i64).message("Gaji pokok tidak wajar."),
        label = "Gaji pokok"
    )]
    pub basic: i64,
    #[validate(between(0, 1_000_000_000_000_i64).message("Tunjangan tetap tidak wajar."), invalid = "Tunjangan tetap harus berupa angka bulat.",
        label = "Tunjangan tetap")]
    pub fixed_allowance: Option<i64>,
    #[validate(
        between(0, 1_000_000_000_000_i64).message("Tunjangan tidak tetap tidak wajar."),
        invalid = "Tunjangan tidak tetap harus berupa angka bulat.",
        label = "Tunjangan tidak tetap"
    )]
    pub variable_allowance: Option<i64>,
    #[validate(max_length(20).message("Golongan paling banyak :max karakter."), invalid = "Golongan harus berupa angka bulat.",
        label = "Golongan")]
    pub grade: Option<String>,
}

impl ValidatesRequest for SalaryForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

impl SalaryForm {
    pub fn command(self) -> SalaryCommand {
        SalaryCommand {
            id: 0,
            employee_id: self.employee_id,
            effective_from: self.effective_from,
            basic: self.basic,
            fixed_allowance: self.fixed_allowance.unwrap_or(0),
            variable_allowance: self.variable_allowance.unwrap_or(0),
            grade: self
                .grade
                .map(|grade| grade.trim().to_owned())
                .filter(|grade| !grade.is_empty()),
        }
    }
}

#[laravel::input]
pub struct SettingsForm {
    pub cutoff_day: Option<u8>,
}

impl ValidatesRequest for SettingsForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

/// Composing a period's preview.
#[laravel::input]
pub struct PreviewForm {
    #[validate(
        required.message("Pilih bulan periode."),
        max_length(7).message("Bulan tidak valid."),
        label = "Bulan"
    )]
    pub month: String,
    pub tenant: Option<String>,
}

impl ValidatesRequest for PreviewForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

/// Locking a period: a permission of its own, so that two people take part.
#[laravel::input]
pub struct LockForm {
    pub tenant: Option<String>,
}

impl ValidatesRequest for LockForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_LOCK).await
    }
}

/// Sending the hand-overs that were never sent to the accounting system.
#[laravel::input]
pub struct UnsentForm {
    pub tenant: Option<String>,
}

impl ValidatesRequest for UnsentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

/// Giving finance a locked period.
#[laravel::input]
pub struct ExportForm {
    pub tenant: Option<String>,
}

impl ValidatesRequest for ExportForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

/// What finance says it received.
#[laravel::input]
pub struct AcknowledgementForm {
    #[validate(
        required.message("Isi referensi dari penerima."),
        max_length(100).message("Referensi paling banyak :max karakter."),
        label = "Referensi"
    )]
    pub reference: String,
    #[validate(
        required.message("Isi total yang diterima."),
        between(0, 1_000_000_000_000_000_i64).message("Total tidak wajar."),
        label = "Total diterima"
    )]
    pub received_total: i64,
    pub tenant: Option<String>,
}

impl ValidatesRequest for AcknowledgementForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

/// Opening a locked period again.
#[laravel::input]
pub struct ReopeningForm {
    #[validate(
        required.message("Tulis alasan membuka kembali periode."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        invalid = "Alasan harus berupa angka bulat.",
        label = "Alasan"
    )]
    pub reason: String,
    pub tenant: Option<String>,
}

impl ValidatesRequest for ReopeningForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_REOPEN).await
    }
}

/// What finance decides about an exception.
#[laravel::input]
pub struct ExceptionForm {
    #[validate(required.message("Pilih keputusannya."), label = "Keputusan")]
    pub decision: String,
    #[validate(max_length(500).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
    pub tenant: Option<String>,
}

impl ValidatesRequest for ExceptionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

impl ExceptionForm {
    pub fn resolution(&self) -> Option<Resolution> {
        match self.decision.as_str() {
            "postpone" => Some(Resolution::Postpone),
            "waive" => Some(Resolution::Waive),
            "dismiss" => Some(Resolution::Dismiss),
            _ => None,
        }
    }
}

#[laravel::query]
pub struct FormatQuery {
    pub format: Option<String>,
}

/// What another system says it received, when it acknowledges a hand-over by its key.
#[laravel::input]
pub struct AcknowledgementApiForm {
    #[validate(
        required.message("Isi provider_reference."),
        max_length(100).message("provider_reference paling banyak :max karakter."),
        label = "provider_reference"
    )]
    pub provider_reference: String,
    #[validate(
        required.message("Isi total yang diterima."),
        between(0, 1_000_000_000_000_000_i64).message("Total tidak wajar."),
        label = "total"
    )]
    pub total: i64,
}

impl ValidatesRequest for AcknowledgementApiForm {
    // The page asks for the same permission: no shortcut round the check.
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}
