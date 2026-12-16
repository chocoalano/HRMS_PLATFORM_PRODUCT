//! What the recruitment pages send.

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{ValidatesRequest, invalid};

use crate::domains::ats::application::commands::{Consenting, Drafting, Move, Outcome, Registration, Upload, Writing};
use crate::domains::ats::application::services::import_candidates::FileConsent;
use crate::domains::ats::application::services::manage_interviews::{Scheduling, Submitting};
use crate::domains::ats::application::services::manage_pipeline::{Moving, StageEdit};
use crate::domains::ats::domain::{
    CandidateDetails, CandidateFilter, CandidateSource, CandidateStatus, ConsentMethod, Criterion, Details,
    HiringReason, OfferTerms,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

/// `allows` with whichever of `wanted` the person holds, so that the answer is `403` only when they
/// hold none.
async fn holds_one_of(request: &Request, wanted: &[&str]) -> laravel::Result<bool> {
    let workspace = request.extension::<Workspace>().or_abort(500)?;
    for &name in wanted {
        if workspace.can(name).await? {
            return Workspace::allows(request, name).await;
        }
    }

    Workspace::allows(request, wanted[0]).await
}

#[laravel::input]
pub struct RequisitionForm {
    #[validate(
        required.message("Isi judul permintaannya."),
        max_length(150).message("Judul paling banyak :max karakter."),
        label = "Judul"
    )]
    pub title: String,
    #[validate(invalid = "Departemen itu tidak ada.", label = "Departemen")]
    pub department_id: Option<u64>,
    #[validate(
        required.message("Isi nama posisinya."),
        max_length(150).message("Posisi paling banyak :max karakter."),
        label = "Posisi"
    )]
    pub position_title: String,
    #[validate(
        required.message("Isi jumlah orangnya."),
        between(1, 1_000).message("Jumlah orang antara 1 dan 1000."),
        invalid = "Jumlah orang harus berupa angka bulat.",
        label = "Jumlah orang"
    )]
    pub headcount: i64,
    #[validate(required.message("Pilih alasannya."), label = "Alasan")]
    pub reason: String,
    #[validate(max_length(1000).message("Penjelasan paling banyak :max karakter."), label = "Penjelasan")]
    pub reason_note: Option<String>,
    #[validate(
        required.message("Isi gaji terendahnya."),
        between(1, 10_000_000_000).message("Gaji terendah harus lebih dari nol."),
        invalid = "Gaji terendah harus berupa angka bulat.",
        label = "Gaji terendah"
    )]
    pub salary_min: i64,
    #[validate(
        required.message("Isi gaji tertingginya."),
        between(1, 10_000_000_000).message("Gaji tertinggi harus lebih dari nol."),
        invalid = "Gaji tertinggi harus berupa angka bulat.",
        label = "Gaji tertinggi"
    )]
    pub salary_max: i64,
    #[validate(required.message("Isi tanggal targetnya."), invalid = "Tanggal tidak valid.", label = "Tanggal target")]
    pub target_date: Date,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for RequisitionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_REQUEST).await
    }
}

impl RequisitionForm {
    pub fn drafting(self) -> laravel::Result<Drafting> {
        let Some(reason) = HiringReason::parse(&self.reason) else {
            invalid!(reason => "Pilih alasannya.");
        };

        Ok(Drafting {
            details: Details {
                title: self.title,
                department_id: self.department_id,
                position_title: self.position_title,
                headcount: u32::try_from(self.headcount).unwrap_or(0),
                reason,
                reason_note: self.reason_note.unwrap_or_default(),
                salary_min: self.salary_min,
                salary_max: self.salary_max,
                target_date: self.target_date,
            },
            client_key: self.client_key.filter(|key| !key.is_empty()),
        })
    }
}

#[laravel::input]
pub struct SubmissionForm {
    pub tenant: Option<String>,
}

impl ValidatesRequest for SubmissionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_REQUEST).await
    }
}

/// An answer to a request, from the inbox or its page.
#[laravel::input]
pub struct DecisionForm {
    #[validate(required.message("Pilih setuju atau tolak."), label = "Keputusan")]
    pub approved: bool,
    /// The turn the answer is for, as it was shown.
    #[validate(required.message("Muat ulang halaman, lalu putuskan lagi."), label = "Tingkat")]
    pub level: u8,
    #[validate(max_length(300).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for DecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        // Whose turn it is depends on the request, which the use case checks. A manager who only
        // sees their own record answers, and so does HR.
        holds_one_of(request, &[permission::SELF_VIEW, permission::ATS_MANAGE]).await
    }
}

/// Moving a requisition on, taking it back, or lowering how many it asks for.
#[laravel::input]
pub struct StatusForm {
    #[validate(required.message("Pilih tindakannya."), label = "Tindakan")]
    pub action: String,
    #[validate(max_length(500).message("Alasan paling banyak :max karakter."), label = "Alasan")]
    pub reason: Option<String>,
    #[validate(
        between(1, 1_000).message("Jumlah orang antara 1 dan 1000."),
        invalid = "Jumlah orang harus berupa angka bulat.",
        label = "Jumlah orang"
    )]
    pub headcount: Option<i64>,
}

impl ValidatesRequest for StatusForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        // Which action needs which is judged once the action is read.
        holds_one_of(
            request,
            &[permission::ATS_REQUEST, permission::ATS_RECRUIT, permission::ATS_MANAGE],
        )
        .await
    }
}

impl StatusForm {
    pub fn asked(self) -> laravel::Result<Move> {
        Ok(match self.action.as_str() {
            "open" => Move::Open,
            "hold" => Move::Hold,
            "resume" => Move::Resume,
            "close" => Move::Close {
                reason: self.reason.unwrap_or_default(),
            },
            "cancel" => Move::Cancel,
            "headcount" => {
                let Some(headcount) = self.headcount else {
                    invalid!(headcount => "Isi jumlah orangnya.");
                };
                Move::Headcount {
                    headcount: u32::try_from(headcount).unwrap_or(0),
                }
            }
            _ => invalid!(action => "Tindakan itu tidak ada."),
        })
    }
}

/// Who a candidate is, as a form says it. `Workspace::allows` reads the tenant the form was opened
/// for.
#[laravel::input]
pub struct CandidateForm {
    #[validate(
        required.message("Isi nama lengkapnya."),
        max_length(150).message("Nama paling banyak :max karakter."),
        label = "Nama"
    )]
    pub full_name: String,
    #[validate(max_length(254).message("Email paling banyak :max karakter."), label = "Email")]
    pub email: Option<String>,
    #[validate(max_length(30).message("Nomor telepon paling banyak :max karakter."), label = "Nomor telepon")]
    pub phone: Option<String>,
    #[validate(invalid = "Tanggal tidak valid.", label = "Tanggal lahir")]
    pub birth_date: Option<Date>,
    #[validate(required.message("Pilih sumbernya."), label = "Sumber")]
    pub source: String,
    #[validate(max_length(300).message("Catatan sumber paling banyak :max karakter."), label = "Catatan sumber")]
    pub source_note: Option<String>,
    /// The person was shown the record this looks like, and says it is someone else.
    pub allow_duplicate: Option<bool>,
}

impl ValidatesRequest for CandidateForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl CandidateForm {
    pub fn details(self) -> laravel::Result<(CandidateDetails, bool)> {
        let Some(source) = CandidateSource::parse(&self.source) else {
            invalid!(source => "Pilih sumbernya.");
        };
        let given = |text: Option<String>| text.filter(|text| !text.trim().is_empty());

        Ok((
            CandidateDetails {
                full_name: self.full_name,
                email: given(self.email),
                phone: given(self.phone),
                birth_date: self.birth_date,
                source,
                source_note: self.source_note.unwrap_or_default(),
            },
            self.allow_duplicate.unwrap_or(false),
        ))
    }
}

/// A new candidate with the consent that allows keeping them.
#[laravel::input]
pub struct RegistrationForm {
    #[validate(
        required.message("Isi nama lengkapnya."),
        max_length(150).message("Nama paling banyak :max karakter."),
        label = "Nama"
    )]
    pub full_name: String,
    #[validate(max_length(254).message("Email paling banyak :max karakter."), label = "Email")]
    pub email: Option<String>,
    #[validate(max_length(30).message("Nomor telepon paling banyak :max karakter."), label = "Nomor telepon")]
    pub phone: Option<String>,
    #[validate(invalid = "Tanggal tidak valid.", label = "Tanggal lahir")]
    pub birth_date: Option<Date>,
    #[validate(required.message("Pilih sumbernya."), label = "Sumber")]
    pub source: String,
    #[validate(max_length(300).message("Catatan sumber paling banyak :max karakter."), label = "Catatan sumber")]
    pub source_note: Option<String>,
    pub allow_duplicate: Option<bool>,
    #[validate(required.message("Pilih cara persetujuan diperoleh."), label = "Cara persetujuan")]
    pub method: String,
    #[validate(
        required.message("Isi tanggal persetujuan."),
        invalid = "Tanggal tidak valid.",
        label = "Tanggal persetujuan"
    )]
    pub obtained_on: Date,
    #[validate(
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Pilih berkas bukti persetujuan.",
        label = "Bukti persetujuan"
    )]
    pub evidence: Option<UploadedFile>,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for RegistrationForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

fn method_of(typed: &str) -> laravel::Result<ConsentMethod> {
    let Some(method) = ConsentMethod::parse(typed) else {
        invalid!(method => "Pilih cara persetujuan diperoleh.");
    };

    Ok(method)
}

async fn upload_of(file: Option<&UploadedFile>) -> laravel::Result<Option<Upload>> {
    let Some(file) = file else {
        return Ok(None);
    };

    Ok(Some(Upload {
        name: file.client_name().to_owned(),
        contents: file.bytes().await?.to_vec(),
    }))
}

impl RegistrationForm {
    pub async fn registration(self) -> laravel::Result<Registration> {
        let method = method_of(&self.method)?;
        let evidence = upload_of(self.evidence.as_ref()).await?;
        let (details, allow_duplicate) = CandidateForm {
            full_name: self.full_name,
            email: self.email,
            phone: self.phone,
            birth_date: self.birth_date,
            source: self.source,
            source_note: self.source_note,
            allow_duplicate: self.allow_duplicate,
        }
        .details()?;

        Ok(Registration {
            details,
            consent: Consenting {
                method,
                obtained_on: self.obtained_on,
                evidence,
            },
            client_key: self.client_key.filter(|key| !key.is_empty()),
            allow_duplicate,
        })
    }
}

#[laravel::input]
pub struct ConsentForm {
    #[validate(required.message("Pilih cara persetujuan diperoleh."), label = "Cara persetujuan")]
    pub method: String,
    #[validate(
        required.message("Isi tanggal persetujuan."),
        invalid = "Tanggal tidak valid.",
        label = "Tanggal persetujuan"
    )]
    pub obtained_on: Date,
    #[validate(
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Pilih berkas bukti persetujuan.",
        label = "Bukti persetujuan"
    )]
    pub evidence: Option<UploadedFile>,
}

impl ValidatesRequest for ConsentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl ConsentForm {
    pub async fn consenting(self) -> laravel::Result<Consenting> {
        Ok(Consenting {
            method: method_of(&self.method)?,
            obtained_on: self.obtained_on,
            evidence: upload_of(self.evidence.as_ref()).await?,
        })
    }
}

#[laravel::input]
pub struct CvForm {
    #[validate(
        required.message("Pilih berkas CV."),
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Pilih berkas CV.",
        label = "CV"
    )]
    pub file: UploadedFile,
}

impl ValidatesRequest for CvForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl CvForm {
    pub async fn upload(self) -> laravel::Result<Upload> {
        Ok(Upload {
            name: self.file.client_name().to_owned(),
            contents: self.file.bytes().await?.to_vec(),
        })
    }
}

#[laravel::input]
pub struct TalentPoolForm {
    #[validate(required.message("Pilih masuk atau keluar talent pool."), label = "Talent pool")]
    pub talent_pool: bool,
}

impl ValidatesRequest for TalentPoolForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

#[laravel::input]
pub struct MergeForm {
    #[validate(required.message("Pilih catatan yang digabungkan."), label = "Catatan")]
    pub duplicate_id: u64,
}

impl ValidatesRequest for MergeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

/// What narrows the candidate list. A value that names nothing narrows nothing.
#[laravel::query]
pub struct CandidateListQuery {
    pub source: Option<String>,
    pub status: Option<String>,
    pub talent_pool: Option<bool>,
    #[validate(min_value(1))]
    pub page: Option<u32>,
}

impl CandidateListQuery {
    pub fn filter(&self) -> CandidateFilter {
        filter_of(self.source.as_deref(), self.status.as_deref(), self.talent_pool)
    }
}

fn filter_of(source: Option<&str>, status: Option<&str>, talent_pool: Option<bool>) -> CandidateFilter {
    CandidateFilter {
        source: source.and_then(CandidateSource::parse),
        status: status.and_then(CandidateStatus::parse),
        talent_pool,
    }
}

/// A search, sent in a body so that nobody's email or number lands in an address.
#[laravel::input]
pub struct CandidateSearchForm {
    #[validate(max_length(100).message("Pencarian paling banyak :max karakter."), label = "Pencarian")]
    pub q: Option<String>,
    pub source: Option<String>,
    pub status: Option<String>,
    pub talent_pool: Option<bool>,
    #[validate(min_value(1))]
    pub page: Option<u32>,
}

impl ValidatesRequest for CandidateSearchForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl CandidateSearchForm {
    pub fn filter(&self) -> CandidateFilter {
        filter_of(self.source.as_deref(), self.status.as_deref(), self.talent_pool)
    }
}

/// A file of candidates and the consent it stands for. Without `confirm` nothing is saved.
#[laravel::input]
pub struct CandidateImportForm {
    #[validate(
        required.message("Pilih berkasnya."),
        extensions("xlsx", "csv").message("Berkas harus .xlsx atau .csv."),
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Pilih berkasnya.",
        label = "Berkas"
    )]
    pub file: UploadedFile,
    #[validate(required.message("Pilih cara persetujuan diperoleh."), label = "Cara persetujuan")]
    pub method: String,
    #[validate(
        required.message("Isi tanggal persetujuan."),
        invalid = "Tanggal tidak valid.",
        label = "Tanggal persetujuan"
    )]
    pub obtained_on: Date,
    pub confirm: Option<bool>,
}

impl ValidatesRequest for CandidateImportForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl CandidateImportForm {
    pub fn consent(&self) -> laravel::Result<FileConsent> {
        Ok(FileConsent {
            method: method_of(&self.method)?,
            obtained_on: self.obtained_on,
        })
    }
}

#[laravel::input]
pub struct ApplicationForm {
    #[validate(required.message("Pilih lowongannya."), invalid = "Pilih lowongannya.", label = "Lowongan")]
    pub requisition_id: u64,
    #[validate(required.message("Pilih kandidatnya."), invalid = "Pilih kandidatnya.", label = "Kandidat")]
    pub candidate_id: u64,
}

impl ValidatesRequest for ApplicationForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

/// A card sent to another stage, from the version it was shown with.
#[laravel::input]
pub struct MoveForm {
    #[validate(required.message("Pilih tahap tujuannya."), label = "Tahap")]
    pub stage_id: u64,
    #[validate(required.message("Muat ulang halaman, lalu pindahkan lagi."), label = "Versi")]
    pub version: u32,
    #[validate(max_length(500).message("Alasan paling banyak :max karakter."), label = "Alasan")]
    pub reason: Option<String>,
}

impl ValidatesRequest for MoveForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl MoveForm {
    pub fn moving(self) -> Moving {
        Moving {
            stage_id: self.stage_id,
            version: self.version,
            reason: self.reason,
        }
    }
}

#[laravel::input]
pub struct WithdrawalForm {
    #[validate(required.message("Muat ulang halaman, lalu coba lagi."), label = "Versi")]
    pub version: u32,
    #[validate(max_length(500).message("Alasan paling banyak :max karakter."), label = "Alasan")]
    pub reason: Option<String>,
}

impl ValidatesRequest for WithdrawalForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

#[laravel::input]
pub struct StageForm {
    #[validate(
        required.message("Isi nama tahapnya."),
        max_length(60).message("Nama tahap paling banyak :max karakter."),
        label = "Nama tahap"
    )]
    pub name: String,
}

impl ValidatesRequest for StageForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl StageForm {
    pub fn adding(self) -> StageEdit {
        StageEdit::Add { name: self.name }
    }

    pub fn renaming(self, stage_id: u64) -> StageEdit {
        StageEdit::Rename {
            stage_id,
            name: self.name,
        }
    }
}

#[laravel::input]
pub struct StageOrderForm {
    #[validate(
        required.message("Susun tahapnya."),
        max_items(20).message("Paling banyak :max tahap."),
        label = "Urutan tahap"
    )]
    pub stage_ids: Vec<u64>,
}

impl ValidatesRequest for StageOrderForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

/// A form that carries nothing but the tenant it was opened for.
#[laravel::input]
pub struct RecruiterAction {
    pub tenant: Option<String>,
}

impl ValidatesRequest for RecruiterAction {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

/// One thing an interview scores, as typed.
#[laravel::input]
pub struct CriterionForm {
    #[validate(max_length(100).message("Nama kriteria paling banyak :max karakter."), label = "Kriteria")]
    pub name: Option<String>,
    #[validate(invalid = "Bobot harus angka bulat.", label = "Bobot")]
    pub weight: Option<u32>,
}

#[laravel::input]
pub struct InterviewForm {
    #[validate(required.message("Isi tanggal wawancara."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub date: Date,
    #[validate(required.message("Isi jam mulai, contoh 09:00."), max_length(5).message("Jam ditulis seperti 09:00."), label = "Jam mulai")]
    pub starts: String,
    #[validate(required.message("Isi jam selesai, contoh 10:00."), max_length(5).message("Jam ditulis seperti 10:00."), label = "Jam selesai")]
    pub ends: String,
    #[validate(
        required.message("Isi tempat atau tautan rapat."),
        max_length(200).message("Tempat paling banyak :max karakter."),
        label = "Tempat"
    )]
    pub place: String,
    #[validate(max_length(1000).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
    #[validate(
        required.message("Isi kriteria penilaiannya."),
        max_items(10).message("Paling banyak :max kriteria."),
        label = "Kriteria"
    )]
    pub criteria: Vec<CriterionForm>,
    #[validate(
        required.message("Pilih pewawancaranya."),
        max_items(10).message("Paling banyak :max pewawancara."),
        label = "Pewawancara"
    )]
    pub interviewers: Vec<u64>,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for InterviewForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_RECRUIT).await
    }
}

impl InterviewForm {
    pub fn scheduling(self) -> Scheduling {
        Scheduling {
            date: self.date,
            starts: self.starts,
            ends: self.ends,
            place: self.place,
            note: self.note.unwrap_or_default(),
            criteria: self
                .criteria
                .into_iter()
                .map(|one| Criterion {
                    name: one.name.unwrap_or_default(),
                    weight: one.weight.unwrap_or(0),
                })
                .collect(),
            interviewers: self.interviewers,
            client_key: self.client_key.filter(|key| !key.is_empty()),
        }
    }
}

#[laravel::input]
pub struct ScorecardForm {
    #[validate(
        required.message("Beri nilai setiap kriteria."),
        max_items(10).message("Paling banyak :max nilai."),
        label = "Nilai"
    )]
    pub scores: Vec<u8>,
    #[validate(max_length(2000).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for ScorecardForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::ATS_EVALUATE).await
    }
}

impl ScorecardForm {
    pub fn submitting(self) -> Submitting {
        Submitting {
            scores: self.scores,
            note: self.note.unwrap_or_default(),
        }
    }
}

/// Who may act on offers: whoever recruits, and HR.
const OFFERS: [&str; 2] = [permission::ATS_RECRUIT, permission::ATS_MANAGE];

#[laravel::input]
pub struct OfferForm {
    #[validate(required.message("Pilih templat suratnya."), invalid = "Pilih templat suratnya.", label = "Templat")]
    pub template_id: u64,
    #[validate(
        required.message("Isi jabatan yang ditawarkan."),
        max_length(150).message("Jabatan paling banyak :max karakter."),
        label = "Jabatan"
    )]
    pub job_title: String,
    #[validate(
        required.message("Isi gaji yang ditawarkan."),
        between(1, 10_000_000_000).message("Gaji harus lebih dari nol."),
        invalid = "Gaji harus berupa angka bulat.",
        label = "Gaji"
    )]
    pub salary: i64,
    #[validate(required.message("Isi tanggal mulai bekerja."), invalid = "Tanggal tidak valid.", label = "Tanggal mulai")]
    pub start_date: Date,
    #[validate(required.message("Isi batas jawabannya."), invalid = "Tanggal tidak valid.", label = "Batas jawaban")]
    pub expires_on: Date,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for OfferForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        holds_one_of(request, &OFFERS).await
    }
}

impl OfferForm {
    pub fn writing(self) -> Writing {
        Writing {
            terms: OfferTerms {
                job_title: self.job_title,
                salary: self.salary,
                start_date: self.start_date,
                expires_on: self.expires_on,
                template_id: self.template_id,
            },
            client_key: self.client_key.filter(|key| !key.is_empty()),
        }
    }
}

/// Asking for the second approval, or sending.
#[laravel::input]
pub struct OfferAction {
    pub tenant: Option<String>,
}

impl ValidatesRequest for OfferAction {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        holds_one_of(request, &OFFERS).await
    }
}

/// What the candidate answered, as staff record it.
#[laravel::input]
pub struct OfferResponseForm {
    #[validate(required.message("Pilih jawabannya."), label = "Jawaban")]
    pub outcome: String,
    #[validate(max_length(500).message("Alasan paling banyak :max karakter."), label = "Alasan")]
    pub reason: Option<String>,
}

impl ValidatesRequest for OfferResponseForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        holds_one_of(request, &OFFERS).await
    }
}

impl OfferResponseForm {
    pub fn outcome(&self) -> laravel::Result<Outcome> {
        match self.outcome.as_str() {
            "accepted" => Ok(Outcome::Accepted),
            "declined" => Ok(Outcome::Declined),
            "no_response" => Ok(Outcome::NoResponse),
            _ => invalid!(outcome => "Pilih jawabannya."),
        }
    }
}

#[laravel::input]
pub struct OfferWithdrawalForm {
    #[validate(max_length(500).message("Alasan paling banyak :max karakter."), label = "Alasan")]
    pub reason: Option<String>,
}

impl ValidatesRequest for OfferWithdrawalForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        holds_one_of(request, &OFFERS).await
    }
}
