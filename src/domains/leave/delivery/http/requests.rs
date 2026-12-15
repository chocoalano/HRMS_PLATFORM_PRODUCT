//! What the leave pages send.

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::leave::{Accrual, Asking, Attachment, Days, Declaring, Granting, Portion, TypeDetails};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

#[laravel::input]
pub struct RequestForm {
    #[validate(required.message("Pilih jenis cuti."), label = "Jenis cuti")]
    pub leave_type_id: u64,
    #[validate(required.message("Isi tanggal mulai."), invalid = "Tanggal tidak valid.", label = "Mulai")]
    pub starts_on: Date,
    #[validate(required.message("Isi tanggal selesai."), invalid = "Tanggal tidak valid.", label = "Selesai")]
    pub ends_on: Date,
    /// Left out for whole days.
    #[validate(invalid = "Pilih sehari penuh atau salah satu paruh.", label = "Lama")]
    pub portion: Option<Portion>,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
    #[validate(
        mimes("pdf", "jpg", "png").message("Lampiran harus PDF, JPG, atau PNG."),
        max_kilobytes(5120).message("Ukuran lampiran paling besar 5 MB."),
        invalid = "Lampiran tidak bisa dibaca.",
        label = "Lampiran"
    )]
    pub attachment: Option<UploadedFile>,
}

impl ValidatesRequest for RequestForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl RequestForm {
    pub async fn command(self) -> laravel::Result<Asking> {
        let attachment = match self.attachment {
            Some(file) => Some(Attachment {
                name: file.client_name().to_owned(),
                contents: file.bytes().await?.to_vec(),
            }),
            None => None,
        };

        Ok(Asking {
            leave_type_id: self.leave_type_id,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            portion: self.portion,
            reason: self.reason,
            attachment,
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

/// Taking something back, with nothing to fill in but the tenant of the page.
#[laravel::input]
pub struct Removal {
    pub tenant: Option<String>,
}

impl ValidatesRequest for Removal {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

#[laravel::input]
pub struct KeeperRemoval {
    pub tenant: Option<String>,
}

impl ValidatesRequest for KeeperRemoval {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::LEAVE_MANAGE).await
    }
}

#[laravel::input]
pub struct TypeForm {
    #[validate(
        required.message("Isi nama jenis cuti."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama"
    )]
    pub name: String,
    pub paid: Option<bool>,
    pub has_balance: Option<bool>,
    pub half_day: Option<bool>,
    #[validate(between(1, 366).message("Batas per pengajuan antara 1 dan 366 hari."), label = "Batas hari")]
    pub max_days: Option<u16>,
    #[validate(between(0, 366).message("Jatah bawaan antara 0 dan 366 hari."), label = "Jatah bawaan")]
    pub default_days: Option<u16>,
    #[validate(invalid = "Pilih cara memberi jatah.", label = "Cara memberi jatah")]
    pub accrual: Option<Accrual>,
    /// Automatic quotas start with the next period, not this one.
    pub from_next: Option<bool>,
    #[validate(between(0, 366).message("Sisa yang dibawa antara 0 dan 366 hari."), label = "Sisa yang dibawa")]
    pub carry_max: Option<u16>,
    #[validate(between(1, 11).message("Pilih bulan Januari sampai November."), label = "Bulan hangus")]
    pub carry_expiry_month: Option<u8>,
    #[validate(between(0, 600).message("Masa kerja minimal antara 0 dan 600 bulan."), label = "Masa kerja")]
    pub min_service_months: Option<u16>,
    pub needs_attachment: Option<bool>,
    pub employment_types: Option<Vec<String>>,
}

impl ValidatesRequest for TypeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::LEAVE_MANAGE).await
    }
}

impl TypeForm {
    pub fn details(self) -> TypeDetails {
        const KINDS: [&str; 5] = ["permanent", "contract", "probation", "intern", "freelance"];

        TypeDetails {
            name: self.name.trim().to_owned(),
            paid: self.paid.unwrap_or(false),
            has_balance: self.has_balance.unwrap_or(false),
            half_day: self.half_day.unwrap_or(false),
            max_days: self.max_days,
            default_days: self.default_days.unwrap_or(0),
            accrual: self.accrual.unwrap_or_default(),
            accrues_from: None,
            carry_max: self.carry_max,
            carry_expiry_month: self.carry_expiry_month,
            carry_since: None,
            min_service_months: self.min_service_months.unwrap_or(0),
            needs_attachment: self.needs_attachment.unwrap_or(false),
            employment_types: self
                .employment_types
                .unwrap_or_default()
                .into_iter()
                .filter(|kind| KINDS.contains(&kind.as_str()))
                .collect(),
        }
    }
}

#[laravel::input]
pub struct GrantForm {
    #[validate(required.message("Pilih jenis cuti."), label = "Jenis cuti")]
    pub leave_type_id: u64,
    #[validate(required.message("Pilih karyawan."), label = "Karyawan")]
    pub employee_ids: Vec<u64>,
    #[validate(
        required.message("Isi jumlah hari."),
        between(-366, 366).message("Jumlah hari antara -366 dan 366."),
        label = "Jumlah hari"
    )]
    pub days: f64,
    #[validate(max_length(300).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for GrantForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LEAVE_MANAGE).await
    }
}

impl GrantForm {
    /// `None` when the days are not whole or halves.
    pub fn command(self) -> Option<Granting> {
        Some(Granting {
            leave_type_id: self.leave_type_id,
            employee_ids: self.employee_ids,
            days: Days::of(self.days)?,
            note: self.note,
        })
    }
}

#[laravel::input]
pub struct CollectiveForm {
    #[validate(required.message("Isi tanggalnya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub day: Date,
    #[validate(
        required.message("Isi namanya."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama"
    )]
    pub name: String,
    /// Left out when no balance pays for it.
    pub leave_type_id: Option<u64>,
    pub working_ids: Option<Vec<u64>>,
}

impl ValidatesRequest for CollectiveForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::LEAVE_MANAGE).await
    }
}

impl CollectiveForm {
    pub fn command(self) -> Declaring {
        Declaring {
            day: self.day,
            name: self.name,
            leave_type_id: self.leave_type_id,
            working_ids: self.working_ids.unwrap_or_default(),
        }
    }
}

/// The month a calendar is opened at.
#[laravel::query]
pub struct CalendarQuery {
    /// `YYYY-MM`.
    pub month: Option<String>,
}

#[laravel::input]
pub struct DefaultsForm {
    pub tenant: Option<String>,
}

impl ValidatesRequest for DefaultsForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::LEAVE_MANAGE).await
    }
}
