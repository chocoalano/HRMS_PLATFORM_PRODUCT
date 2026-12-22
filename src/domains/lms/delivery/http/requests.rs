//! What the learning pages send.

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{ValidatesRequest, invalid};

use crate::domains::lms::application::commands::{Assigning, Creating, LessonDraft, LessonEdit, LessonUpload};
use crate::domains::lms::domain::{
    CourseSettings, LessonKind, QuestionContent, QuestionKind, QuizSettings, RuleTarget,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy;
use crate::shared::tenancy::workspace::Workspace;

/// A number as typed; a negative one is as far out of range as a huge one.
fn days(typed: Option<i64>) -> Option<u32> {
    typed.map(|days| u32::try_from(days).unwrap_or(u32::MAX))
}

/// Days before a certificate runs out that the course is assigned again, when none is set.
const RENEW_DAYS: u32 = 30;

/// A button that sends nothing but the workspace it was pressed in.
#[laravel::input]
pub struct LmsAction {
    pub tenant: Option<String>,
}

impl ValidatesRequest for LmsAction {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

/// What the person studying sends: nothing but the workspace. How long they studied is not asked.
#[laravel::input]
pub struct StudyAction {
    pub tenant: Option<String>,
}

impl ValidatesRequest for StudyAction {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// The lesson the player is to open.
#[laravel::query]
pub struct LessonQuery {
    pub lesson: Option<u64>,
}

#[laravel::input]
pub struct CourseForm {
    #[validate(
        required.message("Isi judul kursusnya."),
        max_length(150).message("Judul paling banyak :max karakter."),
        label = "Judul"
    )]
    pub title: String,
    #[validate(max_length(2000).message("Deskripsi paling banyak :max karakter."), label = "Deskripsi")]
    pub description: Option<String>,
    pub mandatory: Option<bool>,
    #[validate(invalid = "Tenggat harus angka bulat.", label = "Tenggat")]
    pub due_days: Option<i64>,
    pub certificate: Option<bool>,
    #[validate(invalid = "Masa berlaku harus angka bulat.", label = "Masa berlaku")]
    pub validity_months: Option<i64>,
    #[validate(invalid = "Isi angka bulat.", label = "Tugaskan ulang")]
    pub renew_days: Option<i64>,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for CourseForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl CourseForm {
    pub fn creating(self) -> Creating {
        Creating {
            title: self.title,
            description: self.description.unwrap_or_default(),
            settings: CourseSettings {
                mandatory: self.mandatory.unwrap_or(false),
                due_days: days(self.due_days),
                certificate: self.certificate.unwrap_or(true),
                validity_months: days(self.validity_months),
                renew_days: days(self.renew_days).unwrap_or(RENEW_DAYS),
            },
            client_key: self.client_key.filter(|key| !key.is_empty()),
        }
    }
}

#[laravel::input]
pub struct DescriptionForm {
    #[validate(
        required.message("Isi judul kursusnya."),
        max_length(150).message("Judul paling banyak :max karakter."),
        label = "Judul"
    )]
    pub title: String,
    #[validate(max_length(2000).message("Deskripsi paling banyak :max karakter."), label = "Deskripsi")]
    pub description: Option<String>,
}

impl ValidatesRequest for DescriptionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

#[laravel::input]
pub struct SettingsForm {
    pub mandatory: Option<bool>,
    #[validate(invalid = "Tenggat harus angka bulat.", label = "Tenggat")]
    pub due_days: Option<i64>,
    pub certificate: Option<bool>,
    #[validate(invalid = "Masa berlaku harus angka bulat.", label = "Masa berlaku")]
    pub validity_months: Option<i64>,
    #[validate(invalid = "Isi angka bulat.", label = "Tugaskan ulang")]
    pub renew_days: Option<i64>,
}

impl ValidatesRequest for SettingsForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl SettingsForm {
    pub fn settings(self) -> CourseSettings {
        CourseSettings {
            mandatory: self.mandatory.unwrap_or(false),
            due_days: days(self.due_days),
            certificate: self.certificate.unwrap_or(true),
            validity_months: days(self.validity_months),
            renew_days: days(self.renew_days).unwrap_or(RENEW_DAYS),
        }
    }
}

#[laravel::input]
pub struct ArchivalForm {
    pub archived: Option<bool>,
}

impl ValidatesRequest for ArchivalForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

#[laravel::input]
pub struct ChapterForm {
    #[validate(
        required.message("Isi judul babnya."),
        max_length(150).message("Judul paling banyak :max karakter."),
        label = "Judul bab"
    )]
    pub title: String,
}

impl ValidatesRequest for ChapterForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

/// One place up, or one place down.
#[laravel::input]
pub struct MoveForm {
    pub up: Option<bool>,
}

impl ValidatesRequest for MoveForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

/// The route that takes this has a body limit of its own; see `routes/web.rs`.
#[laravel::input]
pub struct LessonForm {
    #[validate(required.message("Pilih jenis materinya."), label = "Jenis")]
    pub kind: String,
    #[validate(
        required.message("Isi judul materinya."),
        max_length(150).message("Judul paling banyak :max karakter."),
        label = "Judul materi"
    )]
    pub title: String,
    #[validate(max_length(20000).message("Isi materi paling banyak :max karakter."), label = "Isi")]
    pub body: Option<String>,
    #[validate(max_length(2000).message("Tautan paling banyak :max karakter."), label = "Tautan")]
    pub url: Option<String>,
    #[validate(
        max_kilobytes(204800).message("Ukuran berkas paling besar 200 MB."),
        invalid = "Pilih berkas materinya.",
        label = "Berkas"
    )]
    pub file: Option<UploadedFile>,
}

impl ValidatesRequest for LessonForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

/// The upload stays in its temporary file, which lasts as long as the form does.
fn upload(file: &UploadedFile) -> LessonUpload {
    LessonUpload {
        name: file.client_name().to_owned(),
        path: file.path().to_owned(),
        size: file.size(),
    }
}

impl LessonForm {
    /// Borrows the form: dropping it would delete the uploaded file before it is read.
    pub fn draft(&self) -> laravel::Result<LessonDraft> {
        let Some(kind) = LessonKind::parse(&self.kind) else {
            invalid!(kind => "Pilih jenis materinya.");
        };

        Ok(LessonDraft {
            kind,
            title: self.title.clone(),
            body: self.body.clone(),
            url: self.url.clone(),
            file: self.file.as_ref().map(upload),
        })
    }
}

#[laravel::input]
pub struct LessonEditForm {
    #[validate(
        required.message("Isi judul materinya."),
        max_length(150).message("Judul paling banyak :max karakter."),
        label = "Judul materi"
    )]
    pub title: String,
    #[validate(max_length(20000).message("Isi materi paling banyak :max karakter."), label = "Isi")]
    pub body: Option<String>,
    #[validate(max_length(2000).message("Tautan paling banyak :max karakter."), label = "Tautan")]
    pub url: Option<String>,
}

impl ValidatesRequest for LessonEditForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl LessonEditForm {
    pub fn edit(self) -> LessonEdit {
        LessonEdit {
            title: self.title,
            body: self.body,
            url: self.url,
        }
    }
}

#[laravel::input]
pub struct LessonFileForm {
    #[validate(
        required.message("Pilih berkas materinya."),
        max_kilobytes(204800).message("Ukuran berkas paling besar 200 MB."),
        invalid = "Pilih berkas materinya.",
        label = "Berkas"
    )]
    pub file: UploadedFile,
}

impl ValidatesRequest for LessonFileForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl LessonFileForm {
    /// Borrows the form, as `LessonForm::draft` does.
    pub fn upload(&self) -> LessonUpload {
        upload(&self.file)
    }
}

#[laravel::input]
pub struct RuleForm {
    #[validate(required.message("Pilih jenis aturannya."), label = "Jenis")]
    pub kind: String,
    #[validate(max_length(150).message("Nama paling banyak :max karakter."), label = "Nama")]
    pub value: Option<String>,
    #[validate(invalid = "Tanggal tidak valid.", label = "Masuk sejak")]
    pub joined_since: Option<Date>,
}

impl ValidatesRequest for RuleForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl RuleForm {
    /// Orientation without a date takes in whoever joins from today on.
    pub fn target(self) -> laravel::Result<RuleTarget> {
        let name = self.value.unwrap_or_default();

        Ok(match self.kind.as_str() {
            "department" => RuleTarget::Department(name),
            "branch" => RuleTarget::Branch(name),
            "position" => RuleTarget::Position(name),
            "new_hire" => RuleTarget::NewHire {
                since: self.joined_since.unwrap_or_else(tenancy::today),
            },
            _ => invalid!(kind => "Pilih jenis aturannya."),
        })
    }
}

#[laravel::input]
pub struct EnrollmentForm {
    #[validate(
        required.message("Pilih sekurangnya satu karyawan."),
        max_items(500).message("Paling banyak :max orang sekali tugaskan."),
        label = "Karyawan"
    )]
    pub employee_ids: Vec<u64>,
    #[validate(invalid = "Tanggal tidak valid.", label = "Tenggat")]
    pub due_on: Option<Date>,
}

impl ValidatesRequest for EnrollmentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl EnrollmentForm {
    pub fn assigning(self) -> Assigning {
        Assigning {
            employee_ids: self.employee_ids,
            due_on: self.due_on,
        }
    }
}

/// A question of the bank, new or changed.
#[laravel::input]
pub struct QuestionForm {
    #[validate(required.message("Pilih jenis soalnya."), label = "Jenis")]
    pub kind: String,
    #[validate(max_length(100).message("Topik paling banyak :max karakter."), label = "Topik")]
    pub topic: Option<String>,
    #[validate(
        required.message("Tulis soalnya."),
        max_length(1000).message("Soal paling banyak :max karakter."),
        label = "Soal"
    )]
    pub question: String,
    /// Left out for true-or-false, which has its own.
    #[validate(max_items(6).message("Paling banyak :max pilihan."), label = "Pilihan")]
    pub options: Option<Vec<String>>,
    #[validate(invalid = "Tandai jawaban yang benar.", label = "Jawaban benar")]
    pub correct: Option<i64>,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for QuestionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl QuestionForm {
    pub fn content(&self) -> laravel::Result<QuestionContent> {
        let Some(kind) = QuestionKind::parse(&self.kind) else {
            invalid!(kind => "Pilih jenis soalnya.");
        };
        let Some(correct) = self.correct.and_then(|at| u8::try_from(at).ok()) else {
            invalid!(correct => "Tandai jawaban yang benar.");
        };

        Ok(QuestionContent {
            kind,
            topic: self.topic.clone().unwrap_or_default(),
            text: self.question.clone(),
            options: self.options.clone().unwrap_or_default(),
            correct,
        })
    }
}

#[laravel::input]
pub struct QuizForm {
    #[validate(required.message("Isi nilai lulus."), invalid = "Nilai lulus harus angka bulat.", label = "Nilai lulus")]
    pub pass_score: i64,
    #[validate(invalid = "Batas waktu harus angka bulat.", label = "Batas waktu")]
    pub time_limit_minutes: Option<i64>,
    #[validate(
        required.message("Isi batas percobaan."),
        invalid = "Batas percobaan harus angka bulat.",
        label = "Batas percobaan"
    )]
    pub max_attempts: i64,
    #[validate(invalid = "Isi angka bulat.", label = "Soal per percobaan")]
    pub draw: Option<i64>,
    #[validate(
        required.message("Pilih sekurangnya satu soal."),
        max_items(100).message("Paling banyak :max soal."),
        label = "Soal"
    )]
    pub question_ids: Vec<u64>,
}

impl ValidatesRequest for QuizForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

impl QuizForm {
    pub fn settings(&self) -> QuizSettings {
        let number = |typed: i64| u32::try_from(typed).unwrap_or(u32::MAX);

        QuizSettings {
            pass_score: number(self.pass_score),
            time_limit_minutes: days(self.time_limit_minutes),
            max_attempts: number(self.max_attempts),
            draw: days(self.draw),
        }
    }
}

/// One answer: which question, and which of the answers as they were shown.
#[laravel::input]
pub struct AnswerForm {
    pub item: Option<u64>,
    pub choice: Option<u64>,
}

#[laravel::input]
pub struct SubmissionForm {
    pub tenant: Option<String>,
    #[validate(max_items(100).message("Jawaban tidak valid."), label = "Jawaban")]
    pub answers: Option<Vec<AnswerForm>>,
}

impl ValidatesRequest for SubmissionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl SubmissionForm {
    /// The answers that name a question and a place; anything else is a question left unanswered.
    pub fn chosen(&self) -> Vec<(u64, u8)> {
        self.answers
            .iter()
            .flatten()
            .filter_map(|one| Some((one.item?, u8::try_from(one.choice?).ok()?)))
            .collect()
    }
}

/// Moving those behind; `version` is the number the screen named.
#[laravel::input]
pub struct VersionMoveForm {
    #[validate(required.message("Muat ulang halaman, lalu coba lagi."), label = "Versi")]
    pub version: u64,
}

impl ValidatesRequest for VersionMoveForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

/// One more attempt; `allowed` is how many the screen showed.
#[laravel::input]
pub struct AttemptGrantForm {
    #[validate(required.message("Muat ulang halaman, lalu coba lagi."), label = "Percobaan")]
    pub allowed: u64,
}

impl ValidatesRequest for AttemptGrantForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::LMS_MANAGE).await
    }
}

#[laravel::query]
pub struct SerialQuery {
    pub serial: Option<String>,
}
