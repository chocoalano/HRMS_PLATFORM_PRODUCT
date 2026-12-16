//! What the organization's forms send.

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{ValidatesRequest, invalid};

use crate::domains::organization::manage_announcements::{File, Writing};
use crate::domains::organization::{Audience, NewAnnouncement, Poll, PollProblem};
use crate::domains::organization::{DepartmentDetails, LineKind, NewDelegation, NewLine, PositionDetails};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

/// The time zone the company's days are read by, and whether the person knows what changing it does.
#[laravel::input]
pub struct TimeZoneForm {
    #[validate(
        required.message("Pilih zona waktu."),
        max_length(64).message("Zona waktu tidak dikenal."),
        label = "Zona waktu"
    )]
    pub time_zone: String,
    pub knows: Option<bool>,
}

impl ValidatesRequest for TimeZoneForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::PERMISSIONS_MANAGE).await
    }
}

/// A department, and (read by `Workspace::allows`) the tenant of the page.
#[laravel::input]
pub struct DepartmentForm {
    #[validate(
        required.message("Isi kode departemen."),
        max_length(20).message(":Attribute paling banyak :max karakter."),
        label = "Kode"
    )]
    pub code: String,
    #[validate(
        required.message("Isi nama departemen."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama departemen"
    )]
    pub name: String,
    pub parent_id: Option<u64>,
    pub head_employee_id: Option<u64>,
}

impl DepartmentForm {
    pub fn details(self) -> DepartmentDetails {
        DepartmentDetails {
            code: self.code,
            name: self.name,
            parent_id: self.parent_id,
            head_employee_id: self.head_employee_id,
        }
    }
}

impl ValidatesRequest for DepartmentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::EMPLOYEES_UPDATE).await
    }
}

#[laravel::input]
pub struct PositionForm {
    #[validate(
        required.message("Isi kode jabatan."),
        max_length(20).message(":Attribute paling banyak :max karakter."),
        label = "Kode"
    )]
    pub code: String,
    #[validate(
        required.message("Isi nama jabatan."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama jabatan"
    )]
    pub title: String,
    #[validate(
        required.message("Isi tingkat jabatan."),
        min_value(1).message("Tingkat paling kecil 1."),
        max_value(20).message("Tingkat paling besar 20."),
        label = "Tingkat"
    )]
    pub level: i64,
    pub department_id: Option<u64>,
    #[validate(
        min_value(0).message("Kuota tidak boleh kurang dari 0."),
        max_value(10_000).message("Kuota paling banyak 10.000."),
        label = "Kuota"
    )]
    pub quota: Option<i64>,
}

impl PositionForm {
    pub fn details(self) -> PositionDetails {
        PositionDetails {
            code: self.code,
            title: self.title,
            level: self.level,
            department_id: self.department_id,
            quota: self.quota,
        }
    }
}

impl ValidatesRequest for PositionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::EMPLOYEES_UPDATE).await
    }
}

#[laravel::input]
pub struct ReportingLineForm {
    #[validate(required.message("Pilih karyawan."), label = "Karyawan")]
    pub employee_id: u64,
    pub manager_id: Option<u64>,
    #[validate(
        required.message("Pilih jenis garis."),
        one_of("primary", "matrix").message("Jenis garis tidak valid."),
        label = "Jenis garis"
    )]
    pub kind: String,
    #[validate(
        required.message("Isi tanggal berlaku."),
        invalid = "Tanggal berlaku tidak valid.",
        label = "Tanggal berlaku"
    )]
    pub effective_from: Date,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ReportingLineForm {
    pub fn line(self) -> NewLine {
        NewLine {
            employee_id: self.employee_id,
            manager_id: self.manager_id,
            kind: match self.kind.as_str() {
                "matrix" => LineKind::Matrix,
                _ => LineKind::Primary,
            },
            effective_from: self.effective_from,
            reason: self.reason,
        }
    }
}

impl ValidatesRequest for ReportingLineForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// The same proposal from another system, which names its tenant by its token.
#[laravel::input]
pub struct ApiReportingLineForm {
    #[validate(required.message("Pilih karyawan."), label = "Karyawan")]
    pub employee_id: u64,
    pub manager_id: Option<u64>,
    #[validate(
        required.message("Pilih jenis garis."),
        one_of("primary", "matrix").message("Jenis garis tidak valid."),
        label = "Jenis garis"
    )]
    pub kind: String,
    #[validate(
        required.message("Isi tanggal berlaku."),
        invalid = "Tanggal berlaku tidak valid.",
        label = "Tanggal berlaku"
    )]
    pub effective_from: Date,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl From<ApiReportingLineForm> for ReportingLineForm {
    fn from(sent: ApiReportingLineForm) -> Self {
        Self {
            employee_id: sent.employee_id,
            manager_id: sent.manager_id,
            kind: sent.kind,
            effective_from: sent.effective_from,
            reason: sent.reason,
        }
    }
}

impl ValidatesRequest for ApiReportingLineForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let workspace = request.extension::<Workspace>().or_abort(500)?;
        workspace.authorize(permission::EMPLOYEES_UPDATE).await?;

        Ok(true)
    }
}

/// Ends a dotted line.
#[laravel::input]
pub struct LineEndForm {
    #[validate(
        required.message("Isi hari terakhirnya."),
        invalid = "Tanggal tidak valid.",
        label = "Hari terakhir"
    )]
    pub last_day: Date,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for LineEndForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

#[laravel::input]
pub struct LineDecisionForm {
    #[validate(
        required.message("Pilih setuju atau tolak."),
        one_of("approve", "reject").message("Keputusan tidak valid."),
        label = "Keputusan"
    )]
    pub decision: String,
    #[validate(max_length(500).message(":Attribute paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for LineDecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// A manager hands their approvals to someone for a while. HR may do it for them, and they may do
/// it for themselves, so who may submit it is settled in the handler.
#[laravel::input]
pub struct DelegationForm {
    #[validate(required.message("Pilih atasan."), label = "Atasan")]
    pub manager_id: u64,
    #[validate(required.message("Pilih penggantinya."), label = "Pengganti")]
    pub delegate_id: u64,
    #[validate(required.message("Isi tanggal mulai."), invalid = "Tanggal tidak valid.", label = "Mulai")]
    pub starts_on: Date,
    #[validate(required.message("Isi tanggal selesai."), invalid = "Tanggal tidak valid.", label = "Sampai")]
    pub ends_on: Date,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl DelegationForm {
    pub fn delegation(self) -> NewDelegation {
        NewDelegation {
            manager_id: self.manager_id,
            delegate_id: self.delegate_id,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            reason: self.reason,
        }
    }
}

impl ValidatesRequest for DelegationForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        // `allows` refuses outright, so ask first which of the two the person would come in by.
        let workspace = request.extension::<Workspace>().or_abort(500)?;
        let needed = if workspace.can(permission::EMPLOYEES_UPDATE).await? {
            permission::EMPLOYEES_UPDATE
        } else {
            permission::SELF_VIEW
        };

        Workspace::allows(request, needed).await
    }
}

/// The day a page is read for, today when not said, and whose route to work out.
#[laravel::query]
pub struct AsOf {
    pub date: Option<Date>,
    pub employee: Option<u64>,
}

/// An announcement, and (read by `Workspace::allows`) the tenant of the page.
#[laravel::input]
pub struct AnnouncementForm {
    #[validate(
        required.message("Isi judul pengumuman."),
        max_length(150).message(":Attribute paling banyak :max karakter."),
        label = "Judul"
    )]
    pub title: String,
    #[validate(
        required.message("Isi pengumumannya."),
        max_length(5000).message(":Attribute paling banyak :max karakter."),
        label = "Isi"
    )]
    pub body: String,
    #[validate(
        required.message("Pilih untuk siapa pengumuman ini."),
        one_of("company", "branch", "department").message("Pilihan penerima tidak dikenal.")
    )]
    pub audience: String,
    pub branch_id: Option<u64>,
    pub department: Option<String>,
    #[validate(max_length(200).message(":Attribute paling banyak :max karakter."), label = "Pertanyaan")]
    pub poll_question: Option<String>,
    /// One option to a line.
    #[validate(max_length(700).message(":Attribute paling banyak :max karakter."), label = "Pilihan jawaban")]
    pub poll_options: Option<String>,
    pub publish_at: Option<String>,
    #[validate(
        mimes("pdf", "jpg", "png").message("Lampiran harus PDF, JPG, atau PNG."),
        max_kilobytes(5120).message("Ukuran lampiran paling besar 5 MB."),
        invalid = "Lampiran tidak bisa dibaca.",
        label = "Lampiran"
    )]
    pub attachment: Option<UploadedFile>,
    #[serde(default)]
    pub remove_attachment: bool,
}

impl AnnouncementForm {
    /// What was written, or the field that is missing for the audience chosen.
    pub async fn writing(self) -> laravel::Result<Writing> {
        let audience = match self.audience.as_str() {
            "company" => Audience::Company,
            "branch" => match self.branch_id {
                Some(id) => Audience::Branch { id },
                None => invalid!(branch_id => "Pilih cabangnya."),
            },
            _ => match self.department.filter(|name| !name.trim().is_empty()) {
                Some(name) => Audience::Department { name },
                None => invalid!(department => "Pilih departemennya."),
            },
        };

        let poll = match Poll::typed(
            self.poll_question.as_deref().unwrap_or_default(),
            self.poll_options.as_deref().unwrap_or_default(),
        ) {
            Ok(poll) => poll,
            Err(PollProblem::NoQuestion) => invalid!(poll_question => "Isi pertanyaannya."),
            Err(PollProblem::Options) => invalid!(
                poll_options => "Isi 2 sampai 6 pilihan yang berbeda, paling banyak 100 karakter per pilihan."
            ),
        };
        let publish_at = match self.publish_at.filter(|at| !at.is_empty()) {
            Some(at) => match at.parse::<Timestamp>() {
                Ok(at) => Some(at),
                Err(_) => invalid!(publish_at => "Waktu terbit tidak valid."),
            },
            None => None,
        };
        let file = match self.attachment {
            Some(file) => File::Replace {
                name: file.client_name().to_owned(),
                contents: file.bytes().await?.to_vec(),
            },
            None if self.remove_attachment => File::Remove,
            None => File::Keep,
        };

        Ok(Writing {
            content: NewAnnouncement {
                title: self.title,
                body: self.body,
                audience,
                poll,
            },
            file,
            publish_at,
        })
    }
}

/// An answer to a poll, and (read by `Workspace::allows`) the tenant of the page.
#[laravel::input]
pub struct VoteForm {
    #[validate(required.message("Pilih satu jawaban."), label = "Jawaban")]
    pub option: u32,
}

impl ValidatesRequest for VoteForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl ValidatesRequest for AnnouncementForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ANNOUNCEMENTS_MANAGE).await
    }
}
