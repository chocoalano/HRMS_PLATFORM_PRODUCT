//! Every event the platform leaves in the outbox: its name and version, what it says, the keys its
//! payload promises, and how sensitive it is. A new event is not published until it is here: the
//! source scan in `tests/catalog_tests.rs` fails on a name that is published and not listed, and on a
//! listed name nobody publishes.
//!
//! Versions: a key that a receiver may ignore can be added to a `.v1`; a key that goes, or a changed
//! meaning, is a new name (`.v2`), and the `.v1` is published as long as the transition lasts, which
//! is written on its entry. No payload carries free text (a reason, a note, a body): what a person
//! wrote stays in the record and the audit trail. The one exception, `reason` of
//! `hrms.payroll.cutoff_reopened.v1`, was published before the catalog and is named below; its `.v2`
//! has none, and the `.v1` is `deprecated`: a subscription of everything, or of its domain, is not sent
//! it while the `.v2` exists, and only a subscription that names it still is.

use serde_json::Value;

/// How much a payload says about people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Identifiers and counts of things that belong to no one.
    Operational,
    /// Says something of a person: who, and what happened to them.
    Personal,
    /// Carries money.
    Financial,
}

impl Class {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Operational => "operational",
            Self::Personal => "personal",
            Self::Financial => "financial",
        }
    }
}

pub struct Entry {
    pub name: &'static str,
    pub description: &'static str,
    pub class: Class,
    /// Every key a payload of this event may carry.
    pub keys: &'static [&'static str],
    /// Set while a newer version replaces this one and both are published: what is to be done, and
    /// when it ends. Every entry that has it has a newer version in the catalog.
    pub deprecated: Option<&'static str>,
}

const fn event(name: &'static str, class: Class, keys: &'static [&'static str], description: &'static str) -> Entry {
    Entry {
        name,
        description,
        class,
        keys,
        deprecated: None,
    }
}

/// The same entry, marked as one that a newer version replaces.
const fn deprecated(entry: Entry, note: &'static str) -> Entry {
    Entry {
        deprecated: Some(note),
        ..entry
    }
}

/// Keys that hold what a person wrote. None may be promised by an event.
pub const FREE_TEXT_KEYS: &[&str] = &[
    "alasan",
    "body",
    "catatan",
    "comment",
    "comments",
    "description",
    "keterangan",
    "memo",
    "message",
    "note",
    "notes",
    "reason",
    "remark",
    "remarks",
    "text",
];

/// A free-text key that was already published before the catalog, and stays until the event that has
/// it is no longer published. Only a `deprecated` entry may be one.
pub const FREE_TEXT_EXCEPTIONS: &[(&str, &str)] = &[("hrms.payroll.cutoff_reopened.v1", "reason")];

/// Versioned names that are not events of the outbox: the contracts of exports, the versions of
/// rules and declarations, the calls to a provider, and the test ping. The source scan lets these
/// through and checks that each is still in the source.
pub const LABELS: &[&str] = &[
    "hrms.earned_wage.declaration.v1",
    "hrms.earned_wage.disbursement.v1",
    "hrms.earned_wage.provider.v1",
    "hrms.earned_wage.status.v1",
    "hrms.integrations.ping.v1",
    "hrms.payroll.cutoff.v1",
    "hrms.payroll.cutoff.v2",
    "hrms.payroll.cutoff.v3",
    "hrms.payroll.cutoff.v4",
    "hrms.payroll.rules.v1",
    "hrms.payroll.rules.v2",
    "hrms.payroll.rules.v3",
    "hrms.payroll.rules.v4",
    "hrms.receipt.read.v1",
    "hrms.receipt.reader.declaration.v1",
    "hrms.receipt.reader.v1",
];

pub fn find(name: &str) -> Option<&'static Entry> {
    EVENTS.iter().find(|entry| entry.name == name)
}

/// Whether a newer version of the event is published and this one is marked as replaced by it. A
/// pattern that does not name it leaves it out.
pub fn superseded(name: &str) -> bool {
    let Some((stem, digits)) = name.rsplit_once(".v") else {
        return false;
    };
    let Ok(version) = digits.parse::<u32>() else {
        return false;
    };

    find(name).is_some_and(|entry| entry.deprecated.is_some())
        && EVENTS.iter().any(|other| {
            other.name.rsplit_once(".v").is_some_and(|(other_stem, other_digits)| {
                other_stem == stem && other_digits.parse::<u32>().is_ok_and(|newer| newer > version)
            })
        })
}

/// The keys of `payload` that the event does not promise. An event that is not in the catalog
/// promises nothing, so all its keys are named.
pub fn undeclared_keys(name: &str, payload: &Value) -> Vec<String> {
    let Some(object) = payload.as_object() else {
        return Vec::new();
    };
    let promised = find(name).map_or(&[][..], |entry| entry.keys);

    object
        .keys()
        .filter(|key| !promised.contains(&key.as_str()))
        .cloned()
        .collect()
}

pub const EVENTS: &[Entry] = &[
    event(
        "hrms.analytics.metric_certified.v1",
        Class::Operational,
        &["metric_key", "version", "class"],
        "Sebuah metrik analitik disertifikasi untuk tenant ini pada versi tertentu.",
    ),
    event(
        "hrms.analytics.report_saved.v1",
        Class::Operational,
        &["report_id", "version", "dataset", "class", "visibility"],
        "Definisi laporan khusus disimpan sebagai versi baru.",
    ),
    event(
        "hrms.ats.application_added.v1",
        Class::Personal,
        &["application_id", "candidate_id", "requisition_id", "stage_id", "status"],
        "Lamaran kandidat ditambahkan ke sebuah permintaan.",
    ),
    event(
        "hrms.ats.application_moved.v1",
        Class::Personal,
        &[
            "application_id",
            "candidate_id",
            "requisition_id",
            "stage_id",
            "status",
            "from_stage_id",
        ],
        "Lamaran pindah tahap, atau selesai (diterima atau ditolak).",
    ),
    event(
        "hrms.ats.application_withdrawn.v1",
        Class::Personal,
        &["application_id", "candidate_id", "requisition_id", "stage_id", "status"],
        "Lamaran kandidat ditarik.",
    ),
    event(
        "hrms.ats.candidate_consent_recorded.v1",
        Class::Personal,
        &["candidate_id", "consent_id"],
        "Persetujuan pemrosesan data kandidat dicatat.",
    ),
    event(
        "hrms.ats.candidate_converted.v1",
        Class::Personal,
        &[
            "application_id",
            "candidate_id",
            "requisition_id",
            "employee_id",
            "mode",
            "start_date",
        ],
        "Kandidat diterima dan dijadikan karyawan.",
    ),
    event(
        "hrms.ats.candidate_created.v1",
        Class::Personal,
        &["candidate_id", "consent_id"],
        "Kandidat baru dicatat (consent_id kosong pada impor).",
    ),
    event(
        "hrms.ats.candidate_cv_uploaded.v1",
        Class::Personal,
        &["candidate_id", "replaced"],
        "CV kandidat diunggah atau diganti.",
    ),
    event(
        "hrms.ats.candidate_data_removed.v1",
        Class::Personal,
        &["candidate_id", "how", "asked"],
        "Data kandidat dianonimkan atau dihapus oleh masa retensi atau permintaan kandidat.",
    ),
    event(
        "hrms.ats.candidate_data_request_cancelled.v1",
        Class::Personal,
        &["candidate_id", "request_id", "kind"],
        "Permintaan data kandidat (tarik persetujuan atau hapus) dibatalkan.",
    ),
    event(
        "hrms.ats.candidate_data_request_recorded.v1",
        Class::Personal,
        &["candidate_id", "request_id", "kind"],
        "Permintaan data kandidat (tarik persetujuan atau hapus) dicatat.",
    ),
    event(
        "hrms.ats.candidate_talent_pool_changed.v1",
        Class::Personal,
        &["candidate_id", "talent_pool"],
        "Kandidat masuk atau keluar dari talent pool.",
    ),
    event(
        "hrms.ats.candidate_updated.v1",
        Class::Personal,
        &["candidate_id", "fields"],
        "Data kandidat diubah; hanya nama bidang yang berubah, tanpa nilainya.",
    ),
    event(
        "hrms.ats.candidates_merged.v1",
        Class::Personal,
        &["candidate_id", "merged_candidate_id", "combined_requisition_ids"],
        "Dua kandidat yang sama digabung menjadi satu.",
    ),
    event(
        "hrms.ats.interview_cancelled.v1",
        Class::Personal,
        &["interview_id", "application_id"],
        "Wawancara dibatalkan.",
    ),
    event(
        "hrms.ats.interview_rescheduled.v1",
        Class::Personal,
        &["interview_id", "application_id", "revision"],
        "Jadwal wawancara diubah.",
    ),
    event(
        "hrms.ats.interview_scheduled.v1",
        Class::Personal,
        &["interview_id", "application_id", "interviewer_ids"],
        "Wawancara dijadwalkan.",
    ),
    event(
        "hrms.ats.offer_accepted.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja diterima kandidat; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_approved.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja disetujui; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_created.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja dibuat; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_declined.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja ditolak kandidat; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_expired.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja kedaluwarsa; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_no_response.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja ditutup karena kandidat tidak menjawab; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_rejected.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja ditolak penyetuju; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_sent.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja dikirim ke kandidat; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_submitted.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja diajukan untuk persetujuan; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_updated.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja diubah; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.offer_withdrawn.v1",
        Class::Personal,
        &["offer_id", "application_id", "requisition_id", "version", "status"],
        "Penawaran kerja ditarik; tanpa nominal gaji.",
    ),
    event(
        "hrms.ats.onboarding_task_completed.v1",
        Class::Personal,
        &["task_id", "conversion_id", "employee_id", "kind"],
        "Tugas onboarding karyawan baru diselesaikan.",
    ),
    event(
        "hrms.ats.requisition_approved.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja disetujui; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_cancelled.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja dibatalkan; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_closed.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja ditutup; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_created.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja dibuat; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_filled.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja terpenuhi seluruhnya; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_headcount_changed.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja jumlah kebutuhan diubah; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_held.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja ditahan; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_opened.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja dibuka; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_rejected.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja ditolak; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_resumed.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja dilanjutkan; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.requisition_submitted.v1",
        Class::Operational,
        &[
            "requisition_id",
            "number",
            "status",
            "headcount",
            "hired_count",
            "department_id",
        ],
        "Permintaan tenaga kerja diajukan untuk persetujuan; tanpa anggaran gaji.",
    ),
    event(
        "hrms.ats.scorecard_submitted.v1",
        Class::Personal,
        &["interview_id", "application_id", "evaluator_employee_id"],
        "Penilai mengirim scorecard wawancara; isi penilaian tidak disertakan.",
    ),
    event(
        "hrms.ats.stages_changed.v1",
        Class::Operational,
        &["requisition_id", "stage_id"],
        "Tahap pipeline sebuah permintaan diubah.",
    ),
    event(
        "hrms.attendance.clocked_in.v1",
        Class::Personal,
        &[
            "punch_id",
            "employee_id",
            "work_date",
            "outside",
            "unscheduled",
            "low_accuracy",
            "mocked",
            "on_network",
            "kiosk_id",
            "face",
        ],
        "Karyawan absen masuk.",
    ),
    event(
        "hrms.attendance.clocked_out.v1",
        Class::Personal,
        &[
            "punch_id",
            "employee_id",
            "work_date",
            "outside",
            "unscheduled",
            "low_accuracy",
            "mocked",
            "on_network",
            "kiosk_id",
            "face",
        ],
        "Karyawan absen pulang.",
    ),
    event(
        "hrms.attendance.correction_approved.v1",
        Class::Personal,
        &["correction", "employee_id", "work_date"],
        "Koreksi absensi disetujui dan berlaku. Tetap diterbitkan; keputusan lengkap ada di correction_decided.",
    ),
    event(
        "hrms.attendance.correction_decided.v1",
        Class::Personal,
        &["correction", "employee_id", "work_date", "decision"],
        "Koreksi absensi diputuskan: decision berisi approved atau rejected. Catatan penolakan tidak disertakan.",
    ),
    event(
        "hrms.attendance.exception.v1",
        Class::Personal,
        &[
            "punch_id",
            "employee_id",
            "work_date",
            "outside",
            "unscheduled",
            "low_accuracy",
            "mocked",
            "on_network",
            "kiosk_id",
            "face",
        ],
        "Absen perlu ditinjau (di luar lokasi, tanpa jadwal, akurasi rendah, atau lokasi palsu).",
    ),
    event(
        "hrms.cash_advance.disbursed.v1",
        Class::Financial,
        &[
            "advance_id",
            "employee_id",
            "principal",
            "tenor",
            "interest_bps",
            "interest_total",
            "total",
        ],
        "Kasbon dicairkan dengan jadwal cicilan.",
    ),
    event(
        "hrms.cash_advance.settled.v1",
        Class::Financial,
        &[
            "advance_id",
            "employee_id",
            "remaining",
            "principal",
            "interest_due",
            "interest_waived",
            "early",
        ],
        "Kasbon lunas, lewat potongan payroll atau pelunasan awal (early).",
    ),
    event(
        "hrms.earned_wage.paid.v1",
        Class::Financial,
        &["withdrawal_id", "employee_id", "period", "amount", "fee", "reference"],
        "Penarikan upah lebih awal dibayar penyedia.",
    ),
    event(
        "hrms.earned_wage.repaid.v1",
        Class::Financial,
        &["cutoff_id", "withdrawals", "total"],
        "Penarikan upah lebih awal dilunasi lewat potongan payroll sebuah periode.",
    ),
    event(
        "hrms.employee.created.v1",
        Class::Personal,
        &["employee_id", "employee_number", "fields"],
        "Karyawan ditambahkan.",
    ),
    event(
        "hrms.employee.movement.v1",
        Class::Personal,
        &[
            "employee_id",
            "employee_number",
            "movement",
            "effective_date",
            "prorate",
            "affects_salary",
            "cancelled",
        ],
        "Mutasi, promosi, atau perubahan kerja disetujui (atau dibatalkan) dengan tanggal berlaku.",
    ),
    event(
        "hrms.employee.terminated.v1",
        Class::Personal,
        &["employee_id", "employee_number", "fields"],
        "Hubungan kerja karyawan berakhir.",
    ),
    event(
        "hrms.employee.updated.v1",
        Class::Personal,
        &["employee_id", "employee_number", "fields"],
        "Data karyawan diubah; hanya nama bidang yang berubah.",
    ),
    event(
        "hrms.lms.certificate_issued.v1",
        Class::Personal,
        &[
            "certificate_id",
            "enrollment_id",
            "employee_id",
            "course_id",
            "version_id",
            "expires_on",
        ],
        "Sertifikat belajar diterbitkan; nomor seri tidak disertakan.",
    ),
    event(
        "hrms.lms.course_assigned.v1",
        Class::Personal,
        &["version_id", "employee_ids", "course_id"],
        "Kursus ditugaskan kepada karyawan.",
    ),
    event(
        "hrms.lms.course_completed.v1",
        Class::Personal,
        &["enrollment_id", "version_id", "employee_id", "course_id"],
        "Karyawan menyelesaikan kursus.",
    ),
    event(
        "hrms.lms.course_published.v1",
        Class::Operational,
        &["version_id", "number", "course_id"],
        "Versi kursus diterbitkan.",
    ),
    event(
        "hrms.organization.announcement_published.v1",
        Class::Operational,
        &["id", "version", "audience"],
        "Pengumuman perusahaan diterbitkan.",
    ),
    event(
        "hrms.organization.changed.v1",
        Class::Operational,
        &["kind", "id", "action"],
        "Struktur organisasi (departemen, jabatan, dan sejenisnya) berubah.",
    ),
    event(
        "hrms.organization.reporting_line_changed.v1",
        Class::Personal,
        &["employee_id", "kind", "effective_date", "prorate"],
        "Garis atasan karyawan berubah.",
    ),
    event(
        "hrms.organization.time_zone_changed.v1",
        Class::Operational,
        &["from", "to"],
        "Zona waktu tenant diganti.",
    ),
    event(
        "hrms.overtime.approved.v1",
        Class::Personal,
        &["request_id", "employee_id", "work_date", "start_minute", "end_minute"],
        "Pengajuan lembur disetujui pada keputusan akhir; tanpa alasan.",
    ),
    event(
        "hrms.overtime.cancelled.v1",
        Class::Personal,
        &[
            "request_id",
            "employee_id",
            "work_date",
            "start_minute",
            "end_minute",
            "was",
        ],
        "Pengajuan lembur dibatalkan; `was` berisi keadaan sebelumnya, `pending` atau `approved`.",
    ),
    event(
        "hrms.overtime.rejected.v1",
        Class::Personal,
        &["request_id", "employee_id", "work_date", "start_minute", "end_minute"],
        "Pengajuan lembur ditolak; tanpa alasan.",
    ),
    event(
        "hrms.overtime.requested.v1",
        Class::Personal,
        &["request_id", "employee_id", "work_date", "start_minute", "end_minute"],
        "Pengajuan lembur diajukan; tanpa alasan.",
    ),
    event(
        "hrms.payroll.cutoff_acknowledged.v1",
        Class::Financial,
        &["period", "version", "reference", "total"],
        "Finance mengakui penerimaan periode payroll.",
    ),
    event(
        "hrms.payroll.cutoff_exported.v1",
        Class::Financial,
        &["idempotency_key", "checksum", "period", "version", "total"],
        "Periode payroll diserahkan ke Finance; tanpa baris per orang.",
    ),
    event(
        "hrms.payroll.cutoff_locked.v1",
        Class::Financial,
        &["period", "version", "rule_version", "total", "employees", "lines"],
        "Periode payroll dikunci dan snapshot final dibuat.",
    ),
    deprecated(
        event(
            "hrms.payroll.cutoff_reopened.v1",
            Class::Financial,
            &["period", "from_state", "from_version", "to_version", "reason"],
            "Periode payroll dibuka kembali. reason adalah pengecualian tertulis atas aturan tanpa teks bebas (lihat catatan katalog).",
        ),
        "Usang: diganti hrms.payroll.cutoff_reopened.v2 (tanpa reason). Pola luas tidak lagi mengirimnya; hanya langganan yang menyebut namanya. Dihentikan bila tidak ada lagi langganan tersurat ke .v1.",
    ),
    event(
        "hrms.payroll.cutoff_reopened.v2",
        Class::Financial,
        &["period", "from_state", "from_version", "to_version"],
        "Periode payroll dibuka kembali; tanpa alasan tertulis (teks bebas tidak ikut keluar).",
    ),
    event(
        "hrms.payroll.deduction_reconciled.v1",
        Class::Financial,
        &[
            "period",
            "version",
            "installments",
            "settled",
            "installment_id",
            "amount",
            "decision",
        ],
        "Potongan cicilan direkonsiliasi saat pengakuan, atau satu potongan gagal diputuskan.",
    ),
    event(
        "hrms.performance.action_item_saved.v1",
        Class::Personal,
        &["action_item_id", "meeting_id", "status"],
        "Action item 1-on-1 disimpan.",
    ),
    event(
        "hrms.performance.checkin_recorded.v1",
        Class::Personal,
        &["checkin_id", "goal_id", "cycle_id", "employee_id"],
        "Check-in capaian target dicatat.",
    ),
    event(
        "hrms.performance.cycle_advanced.v1",
        Class::Operational,
        &["cycle_id", "from", "to"],
        "Siklus kinerja pindah tahap.",
    ),
    event(
        "hrms.performance.cycle_created.v1",
        Class::Operational,
        &["cycle_id"],
        "Siklus kinerja dibuat.",
    ),
    event(
        "hrms.performance.feedback_given.v1",
        Class::Personal,
        &["feedback_id", "visibility"],
        "Umpan balik diberikan; isi dan penerimanya tidak disertakan.",
    ),
    event(
        "hrms.performance.goal_removed.v1",
        Class::Personal,
        &["goal_id", "cycle_id", "employee_id"],
        "Target kinerja dihapus.",
    ),
    event(
        "hrms.performance.goal_saved.v1",
        Class::Personal,
        &["goal_id", "cycle_id", "employee_id"],
        "Target kinerja disimpan.",
    ),
    event(
        "hrms.performance.meeting_scheduled.v1",
        Class::Personal,
        &["meeting_id"],
        "Pertemuan 1-on-1 dijadwalkan.",
    ),
    event(
        "hrms.performance.participants_changed.v1",
        Class::Personal,
        &["cycle_id", "added", "removed"],
        "Peserta siklus kinerja ditambah atau dikurangi.",
    ),
    event(
        "hrms.performance.peer_decided.v1",
        Class::Personal,
        &["cycle_id", "employee_id", "approved"],
        "Usulan rekan penilai diputuskan.",
    ),
    event(
        "hrms.performance.peers_proposed.v1",
        Class::Personal,
        &["cycle_id", "employee_id"],
        "Rekan penilai diusulkan.",
    ),
    event(
        "hrms.performance.plan_approved.v1",
        Class::Personal,
        &["cycle_id", "employee_id", "version"],
        "Rencana target kinerja disetujui atasan.",
    ),
    event(
        "hrms.performance.plan_returned.v1",
        Class::Personal,
        &["cycle_id", "employee_id", "version"],
        "Rencana target kinerja dikembalikan atasan.",
    ),
    event(
        "hrms.performance.plan_submitted.v1",
        Class::Personal,
        &["cycle_id", "employee_id", "version"],
        "Rencana target kinerja dikirim ke atasan.",
    ),
    event(
        "hrms.performance.result_acknowledged.v1",
        Class::Personal,
        &["cycle_id", "employee_id"],
        "Karyawan mengakui hasil kinerja yang diterbitkan.",
    ),
    event(
        "hrms.performance.result_calibrated.v1",
        Class::Personal,
        &["cycle_id", "employee_id"],
        "Hasil kinerja dikalibrasi; skor dan alasan tidak disertakan.",
    ),
    event(
        "hrms.performance.results_published.v1",
        Class::Operational,
        &["cycle_id", "results"],
        "Hasil siklus kinerja diterbitkan.",
    ),
    event(
        "hrms.performance.review_submitted.v1",
        Class::Personal,
        &["cycle_id", "employee_id", "relation"],
        "Penilaian dikirim; untuk penilai anonim hanya cycle_id.",
    ),
    event(
        "hrms.reimbursement.paid.v1",
        Class::Financial,
        &[
            "claim_id",
            "employee_id",
            "amount",
            "requested_amount",
            "approved_amount",
            "via",
        ],
        "Klaim reimbursement dibayar, langsung atau lewat payroll (via).",
    ),
    event(
        "hrms.timeoff.approved.v1",
        Class::Personal,
        &[
            "request_id",
            "employee_id",
            "leave_type_id",
            "starts_on",
            "ends_on",
            "days",
        ],
        "Pengajuan cuti disetujui pada keputusan akhir; tanpa alasan dan lampiran.",
    ),
    event(
        "hrms.timeoff.cancelled.v1",
        Class::Personal,
        &[
            "request_id",
            "employee_id",
            "leave_type_id",
            "starts_on",
            "ends_on",
            "days",
            "was",
        ],
        "Pengajuan cuti dibatalkan; `was` berisi keadaan sebelumnya, `pending` atau `approved`.",
    ),
    event(
        "hrms.timeoff.rejected.v1",
        Class::Personal,
        &[
            "request_id",
            "employee_id",
            "leave_type_id",
            "starts_on",
            "ends_on",
            "days",
        ],
        "Pengajuan cuti ditolak; tanpa alasan dan lampiran.",
    ),
    event(
        "hrms.timeoff.requested.v1",
        Class::Personal,
        &[
            "request_id",
            "employee_id",
            "leave_type_id",
            "starts_on",
            "ends_on",
            "days",
        ],
        "Pengajuan cuti diajukan; tanpa alasan dan lampiran.",
    ),
];
