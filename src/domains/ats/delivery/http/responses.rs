//! What the recruitment pages are given.

use std::collections::HashMap;

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::approvals::{ProgressView, Request};
use crate::domains::ats::application::services::import_candidates::{Outcome, Report};
use crate::domains::ats::application::services::manage_candidates::CandidateFile;
use crate::domains::ats::application::services::manage_interviews::{ApplicationFile, Looker, Mine, Panelist};
use crate::domains::ats::application::services::manage_offers::{OfferFile, Version};
use crate::domains::ats::application::services::manage_pipeline::{Applied, Board};
use crate::domains::ats::domain::{
    ApplicationStatus, CONSENT_TEXT, CONSENT_VERSION, Candidate, CandidateSource, CandidateStatus, Consent,
    ConsentMethod, Criterion, HiringReason, HistoryEvent, Match, OfferRefusal, OfferStatus, Requisition,
    RequisitionStatus, Score, Stage, StageKind, consent_covers,
};
use crate::shared::tenancy;

#[derive(Serialize)]
pub struct DepartmentOption {
    pub id: u64,
    pub name: String,
}

#[derive(Serialize)]
pub struct RequisitionView {
    pub id: u64,
    pub number: String,
    pub title: String,
    pub department_id: Option<u64>,
    pub department: Option<String>,
    pub position_title: String,
    pub headcount: u32,
    pub hired_count: u32,
    pub reason: HiringReason,
    pub reason_note: String,
    /// Gross rupiah a month for one person.
    pub salary_min: i64,
    pub salary_max: i64,
    pub target_date: String,
    pub status: RequisitionStatus,
    pub requester: String,
    /// Whether the person looking asked for it.
    pub mine: bool,
    pub progress: Option<ProgressView>,
    pub decision_note: Option<String>,
    pub decided_at: Option<String>,
    pub opened_at: Option<String>,
    pub closed_at: Option<String>,
    pub close_reason: Option<String>,
    pub created_at: String,
}

impl RequisitionView {
    pub fn of(
        found: Requisition,
        viewer_sub: &str,
        people: &HashMap<u64, String>,
        departments: &HashMap<u64, String>,
        approvals: &[Request],
    ) -> Self {
        let details = found.details;

        Self {
            id: found.id,
            number: found.number,
            title: details.title,
            department_id: details.department_id,
            department: details.department_id.and_then(|id| departments.get(&id).cloned()),
            position_title: details.position_title,
            headcount: details.headcount,
            hired_count: found.hired_count,
            reason: details.reason,
            reason_note: details.reason_note,
            salary_min: details.salary_min,
            salary_max: details.salary_max,
            target_date: details.target_date.to_string(),
            status: found.status,
            requester: people.get(&found.requested_by_employee_id).cloned().unwrap_or_default(),
            mine: found.requested_by_sub == viewer_sub,
            progress: approvals
                .iter()
                .find(|request| request.subject_id == found.id)
                .map(ProgressView::from),
            decision_note: found.decision_note,
            decided_at: found.decided_at.map(|at| at.to_string()),
            opened_at: found.opened_at.map(|at| at.to_string()),
            closed_at: found.closed_at.map(|at| at.to_string()),
            close_reason: found.close_reason,
            created_at: found.created_at.to_string(),
        }
    }
}

/// What this person may do with one requisition as it stands. The server checks each again.
#[derive(Serialize, Default)]
pub struct Allowed {
    pub edit: bool,
    pub submit: bool,
    pub cancel: bool,
    pub open: bool,
    pub hold: bool,
    pub resume: bool,
    pub close: bool,
    pub headcount: bool,
    /// The turn they may answer now, when it is theirs.
    pub decide: Option<u8>,
    /// There is a board of candidates to open.
    pub pipeline: bool,
}

/// The wording a candidate agrees to.
#[derive(Serialize)]
pub struct ConsentText {
    pub version: &'static str,
    pub text: &'static str,
}

impl ConsentText {
    pub fn current() -> Self {
        Self {
            version: CONSENT_VERSION,
            text: CONSENT_TEXT,
        }
    }
}

/// A line of the candidate list, which carries nothing that reaches the person.
#[derive(Serialize)]
pub struct CandidateRow {
    pub id: u64,
    pub full_name: String,
    pub source: CandidateSource,
    pub status: CandidateStatus,
    pub talent_pool: bool,
    pub has_cv: bool,
    /// Until when the newest consent holds.
    pub consent_until: Option<String>,
    pub consent_covers: bool,
    pub created_at: String,
}

impl CandidateRow {
    pub fn of(found: &Candidate, consent: Option<&Consent>, today: Date) -> Self {
        Self {
            id: found.id,
            full_name: found.details.full_name.clone(),
            source: found.details.source,
            status: found.status,
            talent_pool: found.talent_pool,
            has_cv: found.cv.is_some(),
            consent_until: consent.map(|one| one.term.expires_on.to_string()),
            consent_covers: consent.is_some_and(|one| consent_covers(&one.term, today)),
            created_at: found.created_at.to_string(),
        }
    }
}

#[derive(Serialize)]
pub struct ConsentView {
    pub id: u64,
    pub text_version: String,
    pub method: ConsentMethod,
    pub obtained_on: String,
    pub expires_on: String,
    pub covers: bool,
    pub has_evidence: bool,
    pub recorded_by: String,
}

#[derive(Serialize)]
pub struct DuplicateView {
    pub id: u64,
    pub full_name: String,
    #[serde(rename = "match")]
    pub matched: Match,
}

#[derive(Serialize)]
pub struct CvView {
    pub name: String,
}

/// Everything of one candidate, for their own page.
#[derive(Serialize)]
pub struct CandidateView {
    #[serde(flatten)]
    pub row: CandidateRow,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub birth_date: Option<String>,
    pub source_note: String,
    pub cv: Option<CvView>,
    pub consents: Vec<ConsentView>,
    pub duplicates: Vec<DuplicateView>,
}

impl CandidateView {
    pub fn of(file: CandidateFile, today: Date) -> Self {
        let row = CandidateRow::of(&file.candidate, file.consents.first(), today);
        let consents = file
            .consents
            .into_iter()
            .map(|one| ConsentView {
                id: one.id,
                recorded_by: file.recorders.get(&one.recorded_by_sub).cloned().unwrap_or_default(),
                text_version: one.text_version,
                method: one.method,
                obtained_on: one.term.obtained_on.to_string(),
                expires_on: one.term.expires_on.to_string(),
                covers: consent_covers(&one.term, today),
                has_evidence: one.evidence.is_some(),
            })
            .collect();
        let duplicates = file
            .duplicates
            .into_iter()
            .map(|(other, matched)| DuplicateView {
                id: other.id,
                full_name: other.details.full_name,
                matched,
            })
            .collect();
        let details = file.candidate.details;

        Self {
            row,
            email: details.email,
            phone: details.phone,
            birth_date: details.birth_date.map(|date| date.to_string()),
            source_note: details.source_note,
            cv: file.candidate.cv.map(|cv| CvView { name: cv.name }),
            consents,
            duplicates,
        }
    }
}

/// What one row of an imported file would do.
#[derive(Serialize)]
pub struct ImportRowView {
    pub row: usize,
    pub name: String,
    pub outcome: &'static str,
    pub message: String,
    pub existing_id: Option<u64>,
}

#[derive(Serialize)]
pub struct ImportPreview {
    pub new: usize,
    pub duplicate: usize,
    pub error: usize,
    pub rows: Vec<ImportRowView>,
}

impl From<Report> for ImportPreview {
    fn from(report: Report) -> Self {
        Self {
            new: report.new,
            duplicate: report.duplicate,
            error: report.error,
            rows: report
                .rows
                .into_iter()
                .map(|one| ImportRowView {
                    row: one.row,
                    name: one.name,
                    outcome: match one.outcome {
                        Outcome::New => "new",
                        Outcome::Duplicate => "duplicate",
                        Outcome::Error => "error",
                    },
                    message: one.message,
                    existing_id: one.existing_id,
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct StageView {
    pub id: u64,
    pub name: String,
    pub kind: StageKind,
}

impl From<&Stage> for StageView {
    fn from(stage: &Stage) -> Self {
        Self {
            id: stage.id,
            name: stage.name.clone(),
            kind: stage.kind,
        }
    }
}

#[derive(Serialize)]
pub struct PipelineRequisition {
    pub id: u64,
    pub number: String,
    pub title: String,
    pub position_title: String,
    pub headcount: u32,
    pub status: RequisitionStatus,
}

impl From<&Requisition> for PipelineRequisition {
    fn from(found: &Requisition) -> Self {
        Self {
            id: found.id,
            number: found.number.clone(),
            title: found.details.title.clone(),
            position_title: found.details.position_title.clone(),
            headcount: found.details.headcount,
            status: found.status,
        }
    }
}

/// One application on the board, with nothing that reaches the person.
#[derive(Serialize)]
pub struct CardView {
    pub id: u64,
    pub candidate_id: u64,
    pub name: String,
    pub stage_id: u64,
    pub status: ApplicationStatus,
    pub version: u32,
    /// Whole days since it last moved.
    pub days: i64,
    pub consent_covers: bool,
}

#[derive(Serialize)]
pub struct Choice {
    pub id: u64,
    pub name: String,
}

#[derive(Serialize)]
pub struct PipelineAllowed {
    pub add: bool,
    pub forward: bool,
    pub end: bool,
    pub stages: bool,
}

/// Days of the company's calendar between a moment and today.
fn days_since(at: Timestamp, today: Date) -> i64 {
    let then = tenancy::zone::local(at).date();

    then.until(today).map_or(0, |span| i64::from(span.get_days()))
}

impl CardView {
    pub fn all(board: &Board, today: Date) -> Vec<Self> {
        board
            .applications
            .iter()
            .filter_map(|one| {
                let candidate = board.candidates.get(&one.candidate_id)?;

                Some(Self {
                    id: one.id,
                    candidate_id: candidate.id,
                    name: candidate.details.full_name.clone(),
                    stage_id: one.stage_id,
                    status: one.status,
                    version: one.version,
                    days: days_since(one.changed_at, today),
                    consent_covers: board.covered.contains(&candidate.id),
                })
            })
            .collect()
    }
}

/// One application as a candidate's page and the talent pool list it.
#[derive(Serialize)]
pub struct AppliedView {
    pub id: u64,
    pub requisition_id: u64,
    pub number: String,
    pub title: String,
    pub position_title: String,
    pub stage: String,
    pub status: ApplicationStatus,
}

impl From<Applied> for AppliedView {
    fn from(one: Applied) -> Self {
        Self {
            id: one.application.id,
            requisition_id: one.requisition.id,
            number: one.requisition.number,
            title: one.requisition.details.title,
            position_title: one.requisition.details.position_title,
            stage: one.stage,
            status: one.application.status,
        }
    }
}

/// A requisition a candidate can be put forward for.
#[derive(Serialize)]
pub struct Opening {
    pub id: u64,
    pub number: String,
    pub title: String,
    pub position_title: String,
}

impl From<Requisition> for Opening {
    fn from(found: Requisition) -> Self {
        Self {
            id: found.id,
            number: found.number,
            title: found.details.title,
            position_title: found.details.position_title,
        }
    }
}

#[derive(Serialize)]
pub struct TalentRow {
    #[serde(flatten)]
    pub row: CandidateRow,
    pub applications: Vec<AppliedView>,
}

#[derive(Serialize)]
pub struct ApplicationView {
    pub id: u64,
    pub status: ApplicationStatus,
    pub stage_id: u64,
    pub stage: String,
    pub version: u32,
}

/// Who applied, as far as this page goes: no way to reach them and no CV.
#[derive(Serialize)]
pub struct Applicant {
    /// Told to recruiters, who may open the candidate's page.
    pub id: Option<u64>,
    pub name: String,
    pub consent_covers: bool,
}

#[derive(Serialize)]
pub struct HistoryView {
    pub id: u64,
    pub event: HistoryEvent,
    pub from: Option<String>,
    pub to: String,
    pub at: String,
    pub by: Option<String>,
    pub reason: Option<String>,
}

#[derive(Serialize)]
pub struct PanelMember {
    pub id: u64,
    pub name: String,
    pub scored: Option<bool>,
}

#[derive(Serialize)]
pub struct InterviewView {
    pub id: u64,
    pub starts_at: String,
    pub ends: String,
    pub place: String,
    pub note: String,
    pub criteria: Vec<Criterion>,
    pub interviewers: Vec<PanelMember>,
    pub cancelled: bool,
    /// The looker is one of its interviewers.
    pub mine: bool,
    pub can_score: bool,
    pub can_cancel: bool,
}

#[derive(Serialize)]
pub struct ScorecardView {
    pub id: u64,
    pub interview_id: u64,
    pub evaluator: String,
    pub scores: Vec<Score>,
    pub total: u32,
    pub note: String,
    pub submitted_at: String,
    pub mine: bool,
}

#[derive(Serialize)]
pub struct ApplicationAllowed {
    /// Sees the page as whoever recruits does.
    pub recruit: bool,
    pub forward: bool,
    pub end: bool,
    pub schedule: bool,
}

#[derive(Serialize)]
pub struct PanelistView {
    pub id: u64,
    pub name: String,
    pub number: String,
    pub can_score: bool,
}

impl From<Panelist> for PanelistView {
    fn from(one: Panelist) -> Self {
        Self {
            id: one.person.id,
            name: one.person.name,
            number: one.person.number,
            can_score: one.can_score,
        }
    }
}

/// The time of day of a moment, as the company's clocks show it.
fn time_of(at: Timestamp) -> String {
    tenancy::zone::local(at).strftime("%H:%M").to_string()
}

/// What an application's page shows of one file, cut down to what `looker` may know.
pub struct ApplicationPage {
    pub application: ApplicationView,
    pub candidate: Applicant,
    pub history: Vec<HistoryView>,
    pub interviews: Vec<InterviewView>,
    pub scorecards: Vec<ScorecardView>,
    /// Scorecards handed in that the looker does not see yet.
    pub hidden_scores: usize,
}

impl ApplicationPage {
    /// `people` names employees by their id.
    pub fn of(file: ApplicationFile, looker: Looker, people: &HashMap<u64, String>) -> Self {
        let recruits = looker.recruits;
        let stage = file
            .stages
            .iter()
            .find(|stage| stage.id == file.application.stage_id)
            .map(|stage| stage.name.clone())
            .unwrap_or_default();
        let named = |id: &u64| people.get(id).cloned().unwrap_or_default();
        let scored = |interview: u64, employee: u64| {
            file.scorecards
                .iter()
                .any(|card| card.interview_id == interview && card.evaluator_employee_id == employee)
        };
        let hidden_scores = file.handed_in - file.scorecards.len();
        // A recruiter held back by the same rule is not told who has handed in either.
        let tells_who = recruits && hidden_scores == 0;
        let interviews = file
            .interviews
            .iter()
            .map(|one| {
                let mine = looker.employee_id.is_some_and(|me| one.interviewers.contains(&me));
                let cancelled = one.cancelled_at.is_some();
                let has_cards = hidden_scores > 0 || file.scorecards.iter().any(|card| card.interview_id == one.id);

                InterviewView {
                    id: one.id,
                    starts_at: tenancy::stamp(one.starts_at),
                    ends: time_of(one.ends_at),
                    place: one.place.clone(),
                    note: one.note.clone(),
                    criteria: one.criteria.clone(),
                    interviewers: one
                        .interviewers
                        .iter()
                        .map(|id| PanelMember {
                            id: *id,
                            name: named(id),
                            scored: tells_who.then(|| scored(one.id, *id)),
                        })
                        .collect(),
                    cancelled,
                    mine,
                    can_score: mine
                        && looker.evaluates
                        && !cancelled
                        && !looker.employee_id.is_some_and(|me| scored(one.id, me)),
                    can_cancel: recruits && !cancelled && !has_cards,
                }
            })
            .collect();
        let history = file
            .history
            .into_iter()
            .map(|one| HistoryView {
                id: one.id,
                event: one.event,
                from: one.from_stage_name,
                to: one.to_stage_name,
                at: tenancy::stamp(one.at),
                by: recruits.then(|| file.actors.get(&one.by_sub).cloned().unwrap_or_default()),
                reason: one.reason.filter(|_| recruits),
            })
            .collect();
        let scorecards = file
            .scorecards
            .into_iter()
            .map(|card| ScorecardView {
                id: card.id,
                interview_id: card.interview_id,
                evaluator: named(&card.evaluator_employee_id),
                mine: Some(card.evaluator_employee_id) == looker.employee_id,
                scores: card.scores,
                total: card.total,
                note: card.note,
                submitted_at: tenancy::stamp(card.submitted_at),
            })
            .collect();

        Self {
            application: ApplicationView {
                id: file.application.id,
                status: file.application.status,
                stage_id: file.application.stage_id,
                stage,
                version: file.application.version,
            },
            candidate: Applicant {
                id: recruits.then_some(file.candidate.id),
                name: file.candidate.details.full_name,
                consent_covers: file.covered,
            },
            history,
            interviews,
            scorecards,
            hidden_scores,
        }
    }
}

/// One of the looker's interviews.
#[derive(Serialize)]
pub struct MyInterview {
    pub id: u64,
    pub application_id: u64,
    pub candidate: String,
    pub position_title: String,
    pub requisition_title: String,
    pub starts_at: String,
    pub ends: String,
    pub place: String,
    pub scored: bool,
}

impl From<Mine> for MyInterview {
    fn from(one: Mine) -> Self {
        Self {
            id: one.interview.id,
            application_id: one.interview.application_id,
            candidate: one.candidate.details.full_name,
            position_title: one.requisition.details.position_title,
            requisition_title: one.requisition.details.title,
            starts_at: tenancy::stamp(one.interview.starts_at),
            ends: time_of(one.interview.ends_at),
            place: one.interview.place,
            scored: one.scored,
        }
    }
}

/// Why something about an offer was not done, or cannot be, in words.
pub fn offer_refusal(refusal: &OfferRefusal) -> String {
    use OfferRefusal as Refusal;

    let words = match refusal {
        Refusal::Unknown => "Offer itu tidak ada.",
        Refusal::NotOpen => "Lowongan tidak sedang dibuka, jadi offer tidak bisa dibuat atau dikirim.",
        Refusal::NoConsent => "Persetujuan data kandidat tidak berlaku. Catat persetujuan baru di halaman kandidat.",
        Refusal::Ended => "Lamaran ini sudah berakhir.",
        Refusal::CandidateHired => "Kandidat ini sudah diterima sebagai karyawan.",
        Refusal::LiveOffer => "Lamaran ini sudah punya offer yang masih berlaku. Ubah atau tarik yang itu.",
        Refusal::BadStatus => "Status offer ini sudah berubah. Muat ulang halaman.",
        Refusal::BadTitle => "Isi jabatan yang ditawarkan, paling banyak 150 karakter.",
        Refusal::BadSalary => "Gaji harus lebih dari nol.",
        Refusal::BadStart => "Tanggal mulai tidak boleh sudah lewat.",
        Refusal::BadExpiry => "Batas jawaban tidak boleh sudah lewat.",
        Refusal::NoTemplate => "Templat surat itu tidak ada. Pilih yang lain.",
        Refusal::Missing(names) => {
            let names: Vec<&str> = names
                .iter()
                .map(|name| match name.as_str() {
                    "nik" => "NIK",
                    "end_date" => "Tanggal berakhir",
                    other => other,
                })
                .collect();

            return format!(
                "Templat meminta nilai yang tidak ada untuk kandidat: {}. Pilih templat lain atau ubah templatnya.",
                names.join(", ")
            );
        }
        Refusal::NeedsApproval => "Gaji di atas maksimum permintaan. Ajukan persetujuan dulu.",
        Refusal::NoApprovalNeeded => "Gaji tidak di atas maksimum permintaan, jadi bisa langsung dikirim.",
        Refusal::TurnedDown => "Offer ini ditolak penyetuju. Ubah dulu, lalu ajukan lagi.",
        Refusal::Expired => "Batas jawaban offer ini sudah lewat. Buat versi baru.",
        Refusal::NoSeat => "Semua kursi lowongan ini sudah terisi oleh yang dipekerjakan atau menerima offer.",
        Refusal::NeedsReason => "Tulis alasannya.",
        Refusal::LongReason => "Alasan paling banyak 500 karakter.",
        Refusal::OwnRequest => "Anda tidak bisa memutuskan offer yang Anda ajukan sendiri.",
    };

    words.to_owned()
}

/// What may be done to one version now. The server checks each again.
#[derive(Serialize)]
pub struct OfferAllowed {
    pub send: bool,
    pub submit: bool,
    pub revise: bool,
    pub withdraw: bool,
    pub respond: bool,
    pub download: bool,
}

#[derive(Serialize)]
pub struct OfferView {
    pub id: u64,
    pub version: u32,
    pub status: OfferStatus,
    pub job_title: String,
    pub salary: i64,
    pub start_date: String,
    pub expires_on: String,
    pub template_id: u64,
    pub above_budget: bool,
    /// As it was sent, or as it would be now.
    pub letter: Option<String>,
    pub letter_problem: Option<String>,
    pub response_reason: Option<String>,
    pub sent_at: Option<String>,
    pub answered_at: Option<String>,
    pub approval: Option<ProgressView>,
    pub can: OfferAllowed,
}

impl From<Version> for OfferView {
    fn from(one: Version) -> Self {
        let offer = one.offer;
        let (letter, letter_problem) = match one.letter {
            Ok(letter) => (Some(letter), None),
            Err(refusal) => (None, Some(offer_refusal(&refusal))),
        };

        Self {
            id: offer.id,
            version: offer.version,
            status: offer.status,
            job_title: offer.terms.job_title,
            salary: offer.terms.salary,
            start_date: offer.terms.start_date.to_string(),
            expires_on: offer.terms.expires_on.to_string(),
            template_id: offer.terms.template_id,
            above_budget: one.above_budget,
            can: OfferAllowed {
                send: one.send,
                submit: one.submit,
                revise: one.revise,
                withdraw: one.withdraw,
                respond: one.respond,
                download: offer.letter.is_some(),
            },
            letter,
            letter_problem,
            response_reason: offer.response_reason,
            sent_at: offer.sent_at.map(tenancy::stamp),
            answered_at: offer.responded_at.map(tenancy::stamp),
            approval: one.approval.as_ref().map(ProgressView::from),
        }
    }
}

#[derive(Serialize)]
pub struct SeatsView {
    pub headcount: u32,
    pub taken: u32,
    pub offered: u32,
}

/// What a new offer is written against.
#[derive(Serialize)]
pub struct OfferPanel {
    pub salary_min: i64,
    pub salary_max: i64,
    pub today: String,
    pub templates: Vec<Choice>,
    /// Why no offer can be made or sent now.
    pub blocked: Option<String>,
    pub can_create: bool,
    pub seats: SeatsView,
}

/// The offers of an application and what a new one is written against, as its page shows them.
pub fn offer_page(file: OfferFile, today: Date) -> (Vec<OfferView>, OfferPanel) {
    let panel = OfferPanel {
        salary_min: file.salary_min,
        salary_max: file.salary_max,
        today: today.to_string(),
        templates: file
            .templates
            .into_iter()
            .map(|(id, name)| Choice { id, name })
            .collect(),
        blocked: file.blocked.as_ref().map(offer_refusal),
        can_create: file.can_create,
        seats: SeatsView {
            headcount: file.seats.headcount,
            taken: file.seats.taken,
            offered: file.seats.offered,
        },
    };

    (file.versions.into_iter().map(OfferView::from).collect(), panel)
}
