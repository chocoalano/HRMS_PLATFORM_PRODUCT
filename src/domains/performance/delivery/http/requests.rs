//! What the performance pages send.

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{ValidatesRequest, invalid};

use crate::domains::performance::application::commands::{
    Adjusting, Appointing, Creating, Drafting, Recording, Upload,
};
use crate::domains::performance::application::services::manage_action_items::Assigning;
use crate::domains::performance::application::services::manage_feedback::Giving;
use crate::domains::performance::application::services::manage_meetings::Scheduling;
use crate::domains::performance::domain::{
    ActionStatus, Answers, Cadence, CompetencyChoice, CompetencyDetails, CompetencyTarget, CycleDetails, CycleSettings,
    CycleStatus, Decimal, Direction, GoalDetails, GoalKind, GoalLevel, Level, MeasureDetails, MeetingContent,
    MeetingStatus, ParticipantScope, Rating, RelationWeights, Visibility,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

/// Goals and check-ins are written by their owner or by whoever keeps performance; which of the two
/// the person is, the use case decides.
async fn takes_part(request: &Request) -> laravel::Result<bool> {
    let workspace = request.extension::<Workspace>().or_abort(500)?;
    if workspace.can(permission::PERFORMANCE_MANAGE).await? {
        return Workspace::allows(request, permission::PERFORMANCE_MANAGE).await;
    }

    Workspace::allows(request, permission::SELF_VIEW).await
}

fn key(typed: Option<String>) -> Option<String> {
    typed.filter(|key| !key.is_empty())
}

fn number(typed: i64) -> u32 {
    u32::try_from(typed).unwrap_or(u32::MAX)
}

#[laravel::input]
pub struct CycleForm {
    #[validate(
        required.message("Isi nama siklusnya."),
        max_length(120).message("Nama siklus paling banyak :max karakter."),
        label = "Nama siklus"
    )]
    pub name: String,
    #[validate(required.message("Isi tanggal mulainya."), invalid = "Tanggal tidak valid.", label = "Mulai")]
    pub starts_on: Date,
    #[validate(required.message("Isi tanggal selesainya."), invalid = "Tanggal tidak valid.", label = "Selesai")]
    pub ends_on: Date,
    #[validate(
        required.message("Isi batas tanggal masuk peserta."),
        invalid = "Tanggal tidak valid.",
        label = "Batas tanggal masuk"
    )]
    pub join_until: Date,
    #[validate(required.message("Pilih cakupan pesertanya."), label = "Cakupan")]
    pub scope_kind: String,
    pub scope_names: Option<Vec<String>>,
    #[validate(required.message("Pilih frekuensi check-in."), label = "Frekuensi check-in")]
    pub cadence: String,
    #[validate(
        required.message("Isi bobot KPI."),
        between(0, 100).message("Bobot antara 0 dan 100."),
        invalid = "Bobot harus angka bulat.",
        label = "Bobot KPI"
    )]
    pub kpi_weight: i64,
    #[validate(
        required.message("Isi bobot kompetensi."),
        between(0, 100).message("Bobot antara 0 dan 100."),
        invalid = "Bobot harus angka bulat.",
        label = "Bobot kompetensi"
    )]
    pub competency_weight: i64,
    pub scale_labels: Option<Vec<String>>,
    #[validate(
        required.message("Isi bobot atasan."),
        between(0, 100).message("Bobot antara 0 dan 100."),
        invalid = "Bobot harus angka bulat.",
        label = "Bobot atasan"
    )]
    pub manager_weight: i64,
    #[validate(
        required.message("Isi bobot diri sendiri."),
        between(0, 100).message("Bobot antara 0 dan 100."),
        invalid = "Bobot harus angka bulat.",
        label = "Bobot diri sendiri"
    )]
    pub self_weight: i64,
    #[validate(
        required.message("Isi bobot rekan."),
        between(0, 100).message("Bobot antara 0 dan 100."),
        invalid = "Bobot harus angka bulat.",
        label = "Bobot rekan"
    )]
    pub peer_weight: i64,
    #[validate(
        required.message("Isi bobot bawahan."),
        between(0, 100).message("Bobot antara 0 dan 100."),
        invalid = "Bobot harus angka bulat.",
        label = "Bobot bawahan"
    )]
    pub subordinate_weight: i64,
    #[validate(
        required.message("Isi ambang anonimitas."),
        between(3, 20).message("Ambang anonimitas antara 3 dan 20."),
        invalid = "Ambang harus angka bulat.",
        label = "Ambang anonimitas"
    )]
    pub anonymity_threshold: i64,
    #[validate(
        required.message("Isi batas capaian."),
        between(100, 200).message("Batas capaian antara 100 dan 200 persen."),
        invalid = "Batas capaian harus angka bulat.",
        label = "Batas capaian"
    )]
    pub achievement_cap: i64,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for CycleForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERFORMANCE_MANAGE).await
    }
}

impl CycleForm {
    pub fn details(self) -> laravel::Result<CycleDetails> {
        let names: Vec<String> = self
            .scope_names
            .unwrap_or_default()
            .into_iter()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        let scope = match self.scope_kind.as_str() {
            "all" => ParticipantScope::All,
            "departments" => ParticipantScope::Departments(names),
            "branches" => ParticipantScope::Branches(names),
            _ => invalid!(scope_kind => "Pilih cakupan pesertanya."),
        };
        let Some(cadence) = Cadence::parse(&self.cadence) else {
            invalid!(cadence => "Pilih frekuensi check-in.");
        };
        let labels = self
            .scale_labels
            .filter(|labels| !labels.is_empty())
            .unwrap_or_else(|| CycleSettings::default().scale_labels);

        Ok(CycleDetails {
            name: self.name,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            join_until: self.join_until,
            scope,
            cadence,
            settings: CycleSettings {
                kpi_weight: number(self.kpi_weight),
                competency_weight: number(self.competency_weight),
                scale_labels: labels,
                relation_weights: RelationWeights {
                    manager: number(self.manager_weight),
                    self_assessment: number(self.self_weight),
                    peer: number(self.peer_weight),
                    subordinate: number(self.subordinate_weight),
                },
                anonymity_threshold: number(self.anonymity_threshold),
                achievement_cap: number(self.achievement_cap),
            },
        })
    }

    pub fn creating(mut self) -> laravel::Result<Creating> {
        let client_key = key(self.client_key.take());

        Ok(Creating {
            details: self.details()?,
            client_key,
        })
    }
}

/// A button that changes something and sends only which tenant its page was opened for.
#[laravel::input]
pub struct PerformanceAction {
    pub tenant: Option<String>,
}

impl ValidatesRequest for PerformanceAction {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

#[laravel::input]
pub struct AdvancementForm {
    #[validate(required.message("Pilih tahap berikutnya."), label = "Tahap")]
    pub status: String,
}

impl ValidatesRequest for AdvancementForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERFORMANCE_MANAGE).await
    }
}

impl AdvancementForm {
    pub fn next(&self) -> laravel::Result<CycleStatus> {
        match CycleStatus::parse(&self.status) {
            Some(status) if status != CycleStatus::Draft => Ok(status),
            _ => invalid!(status => "Tahap itu belum tersedia."),
        }
    }
}

#[laravel::input]
pub struct ParticipantsForm {
    /// Everyone the cycle's scope takes in.
    pub from_scope: Option<bool>,
    #[validate(max_items(500).message("Paling banyak :max orang sekali tambah."), label = "Karyawan")]
    pub employee_ids: Option<Vec<u64>>,
}

impl ValidatesRequest for ParticipantsForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERFORMANCE_MANAGE).await
    }
}

#[laravel::input]
pub struct ChoiceForm {
    pub competency_id: Option<u64>,
    pub target: Option<String>,
    pub target_name: Option<String>,
}

#[laravel::input]
pub struct CycleCompetenciesForm {
    #[validate(max_items(100).message("Paling banyak :max pilihan."), label = "Kompetensi")]
    pub items: Option<Vec<ChoiceForm>>,
}

impl ValidatesRequest for CycleCompetenciesForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERFORMANCE_MANAGE).await
    }
}

impl CycleCompetenciesForm {
    pub fn choices(self) -> laravel::Result<Vec<CompetencyChoice>> {
        let mut choices = Vec::new();
        for item in self.items.unwrap_or_default() {
            let Some(competency_id) = item.competency_id else {
                invalid!(items => "Pilih kompetensinya pada setiap baris.");
            };
            let Some(target) = item.target.as_deref().and_then(CompetencyTarget::parse) else {
                invalid!(items => "Pilih berlaku untuk siapa pada setiap baris.");
            };
            choices.push(CompetencyChoice {
                competency_id,
                target,
                target_name: item.target_name.unwrap_or_default(),
            });
        }

        Ok(choices)
    }
}

#[laravel::input]
pub struct CompetencyForm {
    #[validate(
        required.message("Isi nama kompetensinya."),
        max_length(120).message("Nama paling banyak :max karakter."),
        label = "Nama"
    )]
    pub name: String,
    #[validate(max_length(1000).message("Deskripsi paling banyak :max karakter."), label = "Deskripsi")]
    pub description: Option<String>,
    pub levels: Option<Vec<String>>,
}

impl ValidatesRequest for CompetencyForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERFORMANCE_MANAGE).await
    }
}

impl CompetencyForm {
    pub fn details(self) -> CompetencyDetails {
        CompetencyDetails {
            name: self.name,
            description: self.description.unwrap_or_default(),
            levels: self.levels.unwrap_or_default(),
        }
    }
}

#[laravel::input]
pub struct MeasureForm {
    /// Set to keep a measure the goal already has.
    pub id: Option<u64>,
    pub title: Option<String>,
    pub direction: Option<String>,
    pub target: Option<String>,
    pub unit: Option<String>,
}

#[laravel::input]
pub struct GoalForm {
    /// Only when the goal is written for the first time.
    pub cycle_id: Option<u64>,
    pub level: Option<String>,
    pub department: Option<String>,
    pub employee_id: Option<u64>,
    #[validate(invalid = "Pilih target induknya.", label = "Target induk")]
    pub parent_id: Option<u64>,
    #[validate(required.message("Pilih KPI atau OKR."), label = "Jenis")]
    pub kind: String,
    #[validate(
        required.message("Isi judul targetnya."),
        max_length(150).message("Judul paling banyak :max karakter."),
        label = "Judul"
    )]
    pub title: String,
    #[validate(max_length(1000).message("Deskripsi paling banyak :max karakter."), label = "Deskripsi")]
    pub description: Option<String>,
    #[validate(
        between(0, 100).message("Bobot antara 1 dan 100."),
        invalid = "Bobot harus angka bulat.",
        label = "Bobot"
    )]
    pub weight: Option<i64>,
    #[validate(
        required.message("Isi ukurannya."),
        max_items(10).message("Paling banyak :max hasil kunci."),
        label = "Ukuran"
    )]
    pub measures: Vec<MeasureForm>,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for GoalForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

impl GoalForm {
    pub fn details(self) -> laravel::Result<GoalDetails> {
        let Some(kind) = GoalKind::parse(&self.kind) else {
            invalid!(kind => "Pilih KPI atau OKR.");
        };
        let mut measures = Vec::with_capacity(self.measures.len());
        for one in self.measures {
            let Some(direction) = one.direction.as_deref().and_then(Direction::parse) else {
                invalid!(measures => "Pilih arah pada setiap ukuran.");
            };
            let target = match (direction, one.target.as_deref().map(str::trim)) {
                // Done or not done: there is no number to type.
                (Direction::Binary, _) => Decimal::whole(1),
                (_, Some(typed)) => {
                    let Some(target) = Decimal::parse(typed) else {
                        invalid!(measures => "Target harus angka nol atau lebih, paling banyak 4 angka di belakang koma.");
                    };
                    target
                }
                (_, None) => invalid!(measures => "Isi angka target pada setiap ukuran."),
            };
            measures.push(MeasureDetails {
                id: one.id,
                title: one.title.unwrap_or_default(),
                direction,
                target,
                unit: one.unit.unwrap_or_default(),
            });
        }

        Ok(GoalDetails {
            parent_id: self.parent_id,
            kind,
            title: self.title,
            description: self.description.unwrap_or_default(),
            weight: number(self.weight.unwrap_or_default()),
            measures,
        })
    }

    /// The cycle the new goal is for, and the goal.
    pub fn drafting(mut self) -> laravel::Result<(u64, Drafting)> {
        let Some(cycle_id) = self.cycle_id else {
            invalid!(title => "Muat ulang halaman, lalu simpan lagi.");
        };
        let Some(level) = self.level.as_deref().and_then(GoalLevel::parse) else {
            invalid!(title => "Muat ulang halaman, lalu simpan lagi.");
        };
        let (department, employee_id) = (self.department.take(), self.employee_id);
        let client_key = key(self.client_key.take());

        Ok((
            cycle_id,
            Drafting {
                level,
                department,
                employee_id,
                details: self.details()?,
                client_key,
            },
        ))
    }
}

/// Sending a set of goals: one's own, or for someone when the person keeps performance.
#[laravel::input]
pub struct SubmissionForm {
    #[validate(required.message("Muat ulang halaman, lalu kirim lagi."), label = "Karyawan")]
    pub employee_id: u64,
}

impl ValidatesRequest for SubmissionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

#[laravel::input]
pub struct DecisionForm {
    #[validate(required.message("Pilih setujui atau kembalikan."), label = "Keputusan")]
    pub approved: bool,
    #[validate(max_length(500).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for DecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

#[laravel::input]
pub struct ValueForm {
    pub measure_id: Option<u64>,
    pub value: Option<String>,
}

#[laravel::input]
pub struct CheckinForm {
    #[validate(max_length(1000).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
    #[validate(max_items(10).message("Paling banyak :max nilai."), label = "Nilai")]
    pub values: Option<Vec<ValueForm>>,
    #[validate(
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Pilih berkas bukti.",
        label = "Bukti"
    )]
    pub evidence: Option<UploadedFile>,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for CheckinForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

impl CheckinForm {
    pub async fn recording(self) -> laravel::Result<Recording> {
        let mut values = Vec::new();
        for one in self.values.unwrap_or_default() {
            // A field left empty says nothing about its measure.
            let Some(typed) = one.value.as_deref().map(str::trim).filter(|typed| !typed.is_empty()) else {
                continue;
            };
            let (Some(measure_id), Some(value)) = (one.measure_id, Decimal::parse(typed)) else {
                invalid!(values => "Nilai harus angka nol atau lebih, paling banyak 4 angka di belakang koma.");
            };
            values.push((measure_id, value));
        }
        let evidence = match &self.evidence {
            Some(file) => Some(Upload {
                name: file.client_name().to_owned(),
                contents: file.bytes().await?.to_vec(),
            }),
            None => None,
        };

        Ok(Recording {
            note: self.note.unwrap_or_default(),
            values,
            evidence,
            client_key: key(self.client_key),
        })
    }
}

#[laravel::input]
pub struct PeersForm {
    #[validate(
        required.message("Pilih sekurangnya satu rekan."),
        max_items(10).message("Paling banyak :max rekan."),
        label = "Rekan"
    )]
    pub peer_ids: Vec<u64>,
}

impl ValidatesRequest for PeersForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

#[laravel::input]
pub struct ProposalDecisionForm {
    #[validate(required.message("Pilih setujui atau tolak."), label = "Keputusan")]
    pub approved: bool,
}

impl ValidatesRequest for ProposalDecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

#[laravel::input]
pub struct RatingForm {
    pub competency_id: Option<u64>,
    pub score: Option<u32>,
    pub comment: Option<String>,
}

/// One review, whether kept as a draft or sent. Its fields are never put in the session.
#[laravel::input]
pub struct ReviewForm {
    #[validate(max_items(100).message("Paling banyak :max kompetensi."), label = "Penilaian")]
    pub answers: Option<Vec<RatingForm>>,
    pub summary: Option<String>,
}

impl ValidatesRequest for ReviewForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

impl ReviewForm {
    pub fn written(self) -> laravel::Result<Answers> {
        let mut ratings = Vec::new();
        for one in self.answers.unwrap_or_default() {
            let Some(competency_id) = one.competency_id else {
                invalid!(answers => "Formulir ini sudah berubah. Muat ulang halaman.");
            };
            ratings.push(Rating {
                competency_id,
                score: one.score,
                comment: one.comment.unwrap_or_default(),
            });
        }

        Ok(Answers {
            ratings,
            summary: self.summary.unwrap_or_default(),
        })
    }
}

#[laravel::query]
pub struct CycleChoiceQuery {
    pub cycle: Option<u64>,
    pub employee: Option<u64>,
}

/// Meetings and feedback are written by the people themselves, whatever else they keep.
async fn has_own(request: &Request) -> laravel::Result<bool> {
    Workspace::allows(request, permission::SELF_VIEW).await
}

fn hour(typed: Option<String>) -> Option<String> {
    typed
        .map(|time| time.trim().replace('.', ":"))
        .filter(|time| !time.is_empty())
}

#[laravel::input]
pub struct MeetingForm {
    #[validate(required.message("Pilih orangnya."), label = "Dengan")]
    pub with_employee_id: u64,
    #[validate(required.message("Isi tanggalnya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub scheduled_on: Date,
    pub scheduled_time: Option<String>,
    #[validate(max_length(2000).message("Agenda paling banyak :max karakter."), label = "Agenda")]
    pub agenda: Option<String>,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for MeetingForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

impl MeetingForm {
    pub fn scheduling(self) -> Scheduling {
        Scheduling {
            with_employee_id: self.with_employee_id,
            content: MeetingContent {
                scheduled_on: self.scheduled_on,
                scheduled_time: hour(self.scheduled_time),
                agenda: self.agenda.unwrap_or_default(),
                shared_notes: String::new(),
            },
            client_key: key(self.client_key),
        }
    }
}

/// What the two of a meeting both write. `revision` is what the page was opened with.
#[laravel::input]
pub struct MeetingContentForm {
    #[validate(required.message("Muat ulang halaman, lalu simpan lagi."), label = "Versi")]
    pub revision: u32,
    #[validate(required.message("Isi tanggalnya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub scheduled_on: Date,
    pub scheduled_time: Option<String>,
    #[validate(max_length(2000).message("Agenda paling banyak :max karakter."), label = "Agenda")]
    pub agenda: Option<String>,
    #[validate(max_length(5000).message("Catatan bersama paling banyak :max karakter."), label = "Catatan bersama")]
    pub shared_notes: Option<String>,
}

impl ValidatesRequest for MeetingContentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

impl MeetingContentForm {
    pub fn content(self) -> MeetingContent {
        MeetingContent {
            scheduled_on: self.scheduled_on,
            scheduled_time: hour(self.scheduled_time),
            agenda: self.agenda.unwrap_or_default(),
            shared_notes: self.shared_notes.unwrap_or_default(),
        }
    }
}

#[laravel::input]
pub struct PrivateNoteForm {
    #[validate(max_length(5000).message("Catatan pribadi paling banyak :max karakter."), label = "Catatan pribadi")]
    pub private_notes: Option<String>,
}

impl ValidatesRequest for PrivateNoteForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

#[laravel::input]
pub struct MeetingStatusForm {
    #[validate(required.message("Pilih statusnya."), label = "Status")]
    pub status: String,
}

impl ValidatesRequest for MeetingStatusForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

impl MeetingStatusForm {
    pub fn chosen(&self) -> laravel::Result<MeetingStatus> {
        match MeetingStatus::parse(&self.status) {
            Some(status) => Ok(status),
            None => invalid!(status => "Pilih statusnya."),
        }
    }
}

#[laravel::input]
pub struct ActionItemForm {
    #[validate(required.message("Pilih pemiliknya."), label = "Pemilik")]
    pub owner_employee_id: u64,
    #[validate(
        required.message("Tulis apa yang perlu dikerjakan."),
        max_length(200).message("Paling banyak :max karakter."),
        label = "Action item"
    )]
    pub action_text: String,
    #[validate(required.message("Isi tenggatnya."), invalid = "Tanggal tidak valid.", label = "Tenggat")]
    pub due_on: Date,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for ActionItemForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

impl ActionItemForm {
    pub fn assigning(self) -> (Assigning, Option<String>) {
        (
            Assigning {
                owner_employee_id: self.owner_employee_id,
                title: self.action_text,
                due_on: self.due_on,
            },
            key(self.client_key),
        )
    }
}

#[laravel::input]
pub struct ActionStatusForm {
    #[validate(required.message("Pilih statusnya."), label = "Status")]
    pub status: String,
}

impl ValidatesRequest for ActionStatusForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

impl ActionStatusForm {
    pub fn chosen(&self) -> laravel::Result<ActionStatus> {
        match ActionStatus::parse(&self.status) {
            Some(status) => Ok(status),
            None => invalid!(status => "Pilih statusnya."),
        }
    }
}

#[laravel::input]
pub struct FeedbackForm {
    #[validate(required.message("Pilih orangnya."), label = "Untuk")]
    pub recipient_id: u64,
    #[validate(required.message("Pilih siapa yang boleh membaca."), label = "Privasi")]
    pub visibility: String,
    #[validate(
        required.message("Tulis isinya."),
        max_length(2000).message("Paling banyak :max karakter."),
        label = "Umpan balik"
    )]
    pub feedback_text: String,
    #[validate(max_length(64).message("Muat ulang halaman, lalu simpan lagi."), label = "Kunci formulir")]
    pub client_key: Option<String>,
}

impl ValidatesRequest for FeedbackForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

impl FeedbackForm {
    pub fn giving(self) -> laravel::Result<Giving> {
        let Some(visibility) = Visibility::parse(&self.visibility) else {
            invalid!(visibility => "Pilih siapa yang boleh membaca.");
        };

        Ok(Giving {
            recipient_employee_id: self.recipient_id,
            visibility,
            body: self.feedback_text,
            client_key: key(self.client_key),
        })
    }
}

#[laravel::query]
pub struct FeedbackQuery {
    pub tab: Option<String>,
    pub before: Option<u64>,
}

/// Who calibrates a cycle, for every department or for those named.
#[laravel::input]
pub struct CommitteeForm {
    #[validate(required.message("Pilih orangnya."), label = "Anggota komite")]
    pub employee_id: u64,
    pub all_departments: Option<bool>,
    pub departments: Option<Vec<String>>,
}

impl ValidatesRequest for CommitteeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERFORMANCE_MANAGE).await
    }
}

impl CommitteeForm {
    pub fn appointing(self) -> Appointing {
        Appointing {
            employee_id: self.employee_id,
            departments: (self.all_departments != Some(true)).then(|| self.departments.unwrap_or_default()),
        }
    }
}

fn level(typed: Option<String>) -> laravel::Result<Option<Level>> {
    match typed.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        None => Ok(None),
        Some(text) => match Level::parse(text) {
            Some(level) => Ok(Some(level)),
            None => invalid!(potential => "Pilih rendah, sedang, atau tinggi."),
        },
    }
}

/// What the committee decides of one person. Whether they may, the use case answers.
#[laravel::input]
pub struct CalibrationForm {
    pub score: Option<String>,
    pub potential: Option<String>,
    pub calibration_reason: Option<String>,
    #[validate(required.message("Muat ulang halaman, lalu simpan lagi."), label = "Revisi")]
    pub revision: u32,
}

impl ValidatesRequest for CalibrationForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        takes_part(request).await
    }
}

impl CalibrationForm {
    pub fn adjusting(self, employee_id: u64) -> laravel::Result<Adjusting> {
        let score = match self.score.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
            None => None,
            Some(text) => match Decimal::parse(text) {
                Some(score) => Some(score),
                None => invalid!(score => "Skor berupa angka 1 sampai 5, paling banyak empat desimal."),
            },
        };

        Ok(Adjusting {
            employee_id,
            score,
            potential: level(self.potential)?,
            reason: self.calibration_reason.unwrap_or_default(),
            revision: self.revision,
        })
    }
}

/// A manager's view of a report's potential.
#[laravel::input]
pub struct PotentialForm {
    pub potential: Option<String>,
}

impl ValidatesRequest for PotentialForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}

impl PotentialForm {
    pub fn given(self) -> laravel::Result<Option<Level>> {
        level(self.potential)
    }
}

/// A person saying they have read their result.
#[laravel::input]
pub struct AcknowledgementForm {
    pub response_text: Option<String>,
}

impl ValidatesRequest for AcknowledgementForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        has_own(request).await
    }
}
