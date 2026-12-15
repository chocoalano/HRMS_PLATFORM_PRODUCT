//! What the overtime pages send.

use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::attendance::minute_of;
use crate::domains::overtime::Asking;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

#[laravel::input]
pub struct RequestForm {
    #[validate(required.message("Isi tanggalnya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub work_date: Date,
    #[validate(required.message("Isi jam mulai."), label = "Jam mulai")]
    pub starts: String,
    #[validate(required.message("Isi jam selesai."), label = "Jam selesai")]
    pub ends: String,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for RequestForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl RequestForm {
    /// The field whose clock time is not one.
    pub fn command(self) -> Result<Asking, &'static str> {
        let start_minute = minute_of(self.starts.trim()).ok_or("starts")?;
        let end_minute = minute_of(self.ends.trim()).ok_or("ends")?;

        Ok(Asking {
            work_date: self.work_date,
            start_minute,
            end_minute,
            reason: self.reason,
        })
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

/// The month the summary is of.
#[laravel::query]
pub struct SummaryQuery {
    /// `YYYY-MM`.
    pub month: Option<String>,
}

#[laravel::input]
pub struct RulesForm {
    #[validate(between(1, 20).message("Tingkat jabatan antara 1 dan 20."), label = "Tingkat")]
    pub exempt_from_level: Option<i64>,
}

impl ValidatesRequest for RulesForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::OVERTIME_MANAGE).await
    }
}
