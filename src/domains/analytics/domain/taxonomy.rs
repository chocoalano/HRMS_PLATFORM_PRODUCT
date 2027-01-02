//! What each audit action is. A row of the trail cannot be changed once written, so its category is
//! not kept in it: it is worked out from the name of the action, here, when the row is read, and a
//! row written years ago and one written today are of the same kind by the same table.
//!
//! The rules are the verbs. Seeing or taking a file is `access`; handing it out is `export`; deciding
//! on a request is `decision`; inviting, linking and taking back are `security`; what a domain's
//! integrations do is `integration`; what the system does by itself (purging, reminding, expiring) is
//! `system`; every other thing a person writes is `change`. A verb that no rule knows has no category,
//! and an action without one, or without a label, fails the scan of the domains' sources (see the
//! tests), so a new action cannot be added without being placed.
//!
//! `employees` keeps the list of what it counts as sensitive. `analytics` may not import another
//! domain's enum, so the names are copied here as literals, and a test reads that domain's source to
//! prove the copies are the same.

/// What kind of thing an action is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// A record was made, changed or removed.
    Change,
    /// Someone decided on a request.
    Decision,
    /// Someone looked at, or took, what is confidential.
    Access,
    /// A file with people's data was handed out.
    Export,
    /// Who may do what, who may come in, and what protects it.
    Security,
    /// What went to, or came from, another system.
    Integration,
    /// What the system did by itself.
    System,
}

impl Category {
    pub const ALL: [Self; 7] = [
        Self::Change,
        Self::Decision,
        Self::Access,
        Self::Export,
        Self::Security,
        Self::Integration,
        Self::System,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Change => "change",
            Self::Decision => "decision",
            Self::Access => "access",
            Self::Export => "export",
            Self::Security => "security",
            Self::Integration => "integration",
            Self::System => "system",
        }
    }

    /// In Indonesian, for a filter and a column.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Change => "Perubahan",
            Self::Decision => "Keputusan",
            Self::Access => "Akses",
            Self::Export => "Ekspor",
            Self::Security => "Keamanan",
            Self::Integration => "Integrasi",
            Self::System => "Sistem",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.as_str() == text)
    }
}

/// What the taxonomy says of an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Classified {
    pub category: Category,
    /// In Indonesian.
    pub label: &'static str,
    /// Whether `employees` counts it among the sensitive ones: seeing, taking or removing what is
    /// confidential.
    pub sensitive: bool,
}

/// What a subject points at, when it is `kind:id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub kind: String,
    pub id: u64,
}

/// The audit actions the access log of `employees` lists, copied from `employees::SENSITIVE_ACTIONS`
/// as the names they are written under.
pub const SENSITIVE_ACTIONS: [&str; 10] = [
    "employee.identity_export_requested",
    "employee.identity_export_approved",
    "employee.identity_export_rejected",
    "employee.identity_viewed",
    "employee.identity_updated",
    "employee.identity_exported",
    "employee.exported",
    "employee.document_uploaded",
    "employee.document_downloaded",
    "employee.document_deleted",
];

/// The same, done in other modules: `employees::SENSITIVE_ELSEWHERE`.
pub const SENSITIVE_ELSEWHERE: [&str; 10] = [
    "payroll.salary_recorded",
    "payroll.exported",
    "leave.attachment_viewed",
    "attendance.selfie_viewed",
    "attendance.evidence_viewed",
    "ats.candidate_viewed",
    "ats.candidate_cv_downloaded",
    "ats.candidate_consent_evidence_viewed",
    "ats.offer_downloaded",
    "ats.onboarding_evidence_viewed",
];

/// Exports whose rows are about a person's money or assessment, and that the lists above do not name.
/// (The hand-over of a pay period to the accounting system is not here: it has its own lock, checksum
/// and acknowledgement, and goes to an endpoint the company registered, not to a person.)
pub const SENSITIVE_EXPORTS_ALSO: [&str; 3] = [
    "payroll.withholding_exported",
    "performance.report_exported",
    "earned_wage.exposure_exported",
];

/// The exports that go through a gate of their own: the request, the approval of another, and a file
/// that is taken once.
pub const GATED_EXPORTS: [&str; 2] = ["employee.identity_exported", "analytics.report_export_downloaded"];

/// Actions that are written where a domain's `events.rs` does not list them.
pub const OUTSIDE_EVENTS: [&str; 4] = [
    "approvals.limit_saved",
    "notifications.settings_changed",
    "notifications.template_saved",
    "payroll.delivery_failed",
];

/// Where the verb of a name does not say what the action is.
const EXCEPTIONS: &[(&str, Category)] = &[
    ("analytics.anomaly_acknowledged", Category::Decision),
    ("analytics.anomaly_dismissed", Category::Decision),
    ("analytics.report_export_downloaded", Category::Export),
    ("analytics.report_export_refused", Category::Security),
    ("analytics.report_run", Category::Access),
    ("ats.offer_no_response", Category::System),
    ("attendance.clocked_in", Category::Change),
    ("attendance.clocked_out", Category::Change),
    ("attendance.face_enrolled", Category::Security),
    ("attendance.face_removed", Category::Security),
    ("attendance.kiosk_token_renewed", Category::Security),
    ("attendance.log_imported", Category::Integration),
    ("attendance.machine_resend_asked", Category::Integration),
    ("attendance.pin_set", Category::Security),
    ("audit.legal_hold_placed", Category::Security),
    ("audit.legal_hold_released", Category::Security),
    ("audit.retention_set", Category::Security),
    ("cash_advance.settled_early", Category::Change),
    ("earned_wage.status_checked", Category::Integration),
    ("earned_wage.unknown", Category::System),
    ("employee.access_revocation_requested", Category::Security),
    ("employee.asset_handed_over", Category::Change),
    ("payroll.deliveries_queued", Category::Integration),
    ("payroll.delivery_failed", Category::Integration),
    ("payroll.export_mismatched", Category::Integration),
    ("performance.plan_returned", Category::Decision),
];

/// The verbs, by what they make an action. The last word of the name is the verb.
const VERBS: &[(Category, &[&str])] = &[
    (Category::Export, &["exported"]),
    (Category::Access, &["viewed", "downloaded", "read"]),
    (
        Category::Decision,
        &[
            "approved",
            "rejected",
            "decided",
            "declined",
            "accepted",
            "agreed",
            "signed",
            "calibrated",
        ],
    ),
    (
        Category::Security,
        &["invited", "revoked", "linked", "unlinked", "delegated"],
    ),
    (
        Category::System,
        &[
            "purged",
            "expired",
            "reminded",
            "escalated",
            "accrued",
            "anonymized",
            "loaded",
        ],
    ),
    (
        Category::Change,
        &[
            "saved",
            "removed",
            "updated",
            "changed",
            "cancelled",
            "archived",
            "requested",
            "created",
            "added",
            "recorded",
            "withdrawn",
            "submitted",
            "assigned",
            "uploaded",
            "sent",
            "reversed",
            "published",
            "imported",
            "deleted",
            "closed",
            "waived",
            "set",
            "scheduled",
            "restored",
            "resolved",
            "proposed",
            "postponed",
            "paid",
            "opened",
            "moved",
            "granted",
            "given",
            "failed",
            "completed",
            "asked",
            "acknowledged",
            "unticked",
            "ticked",
            "unassigned",
            "started",
            "shared",
            "settled",
            "retired",
            "resumed",
            "resent",
            "rescheduled",
            "repaid",
            "reordered",
            "reopened",
            "renamed",
            "released",
            "registered",
            "rated",
            "merged",
            "locked",
            "issued",
            "held",
            "filled",
            "enrolled",
            "ended",
            "drafted",
            "dismissed",
            "disbursed",
            "declared",
            "converted",
            "confirmed",
            "compared",
            "certified",
            "appointed",
            "advanced",
            "adjusted",
            "discarded",
            "prepared",
            "returned",
        ],
    ),
];

/// Every action, with its label in Indonesian, sorted by action.
const LABELS: &[(&str, &str)] = &[
    ("access.branches_updated", "Cabang yang boleh dilihat pengguna diubah"),
    ("access.updated", "Hak akses pengguna diubah"),
    ("analytics.anomaly_acknowledged", "Temuan akses tidak biasa diakui"),
    ("analytics.anomaly_dismissed", "Temuan akses tidak biasa diabaikan"),
    ("analytics.metric_certified", "Metrik disertifikasi"),
    ("analytics.metric_owner_assigned", "Pemilik metrik ditetapkan"),
    ("analytics.metric_retired", "Metrik dipensiunkan"),
    ("analytics.report_archived", "Laporan khusus diarsipkan"),
    ("analytics.report_export_approved", "Ekspor laporan disetujui"),
    ("analytics.report_export_downloaded", "Berkas ekspor laporan diunduh"),
    ("analytics.report_export_refused", "Unduhan ekspor laporan ditolak"),
    ("analytics.report_export_rejected", "Ekspor laporan ditolak"),
    ("analytics.report_export_requested", "Ekspor laporan diminta"),
    ("analytics.report_export_revoked", "Izin unduh ekspor laporan dicabut"),
    ("analytics.report_run", "Laporan khusus dijalankan"),
    ("analytics.report_saved", "Laporan khusus disimpan"),
    ("analytics.report_shared", "Laporan khusus dibagikan"),
    ("analytics.settings_saved", "Pengaturan analytics disimpan"),
    ("approvals.approved", "Pengajuan disetujui"),
    ("approvals.cancelled", "Pengajuan dibatalkan"),
    ("approvals.limit_saved", "Batas persetujuan disimpan"),
    ("approvals.rejected", "Pengajuan ditolak"),
    ("approvals.rule_saved", "Aturan persetujuan disimpan"),
    ("approvals.step_approved", "Langkah persetujuan disetujui"),
    ("approvals.submitted", "Pengajuan dikirim untuk persetujuan"),
    ("ats.application_added", "Lamaran ditambahkan"),
    ("ats.application_moved", "Lamaran dipindah tahap"),
    ("ats.application_withdrawn", "Lamaran ditarik"),
    ("ats.candidate_anonymized", "Data kandidat dianonimkan"),
    (
        "ats.candidate_consent_evidence_viewed",
        "Bukti persetujuan kandidat dilihat",
    ),
    ("ats.candidate_consent_recorded", "Persetujuan kandidat dicatat"),
    ("ats.candidate_converted", "Kandidat dijadikan karyawan"),
    ("ats.candidate_created", "Kandidat dibuat"),
    ("ats.candidate_cv_downloaded", "CV kandidat diunduh"),
    ("ats.candidate_cv_uploaded", "CV kandidat diunggah"),
    (
        "ats.candidate_data_request_cancelled",
        "Permintaan data kandidat dibatalkan",
    ),
    (
        "ats.candidate_data_request_recorded",
        "Permintaan data kandidat dicatat",
    ),
    ("ats.candidate_deleted", "Kandidat dihapus"),
    ("ats.candidate_files_purged", "Berkas kandidat dibersihkan"),
    ("ats.candidate_shared_cv_removed", "CV bersama kandidat dihapus"),
    ("ats.candidate_shared_cv_uploaded", "CV bersama kandidat diunggah"),
    ("ats.candidate_talent_pool_changed", "Kolam talenta kandidat diubah"),
    ("ats.candidate_updated", "Kandidat diubah"),
    ("ats.candidate_viewed", "Profil kandidat dilihat"),
    ("ats.candidates_imported", "Kandidat diimpor"),
    ("ats.candidates_merged", "Kandidat digabung"),
    ("ats.channel_post_recorded", "Penayangan lowongan di kanal dicatat"),
    ("ats.channel_post_removed", "Penayangan lowongan di kanal dihapus"),
    ("ats.interview_cancelled", "Wawancara dibatalkan"),
    ("ats.interview_rescheduled", "Wawancara dijadwalkan ulang"),
    ("ats.interview_scheduled", "Wawancara dijadwalkan"),
    ("ats.offer_accepted", "Penawaran kerja diterima kandidat"),
    ("ats.offer_approved", "Penawaran kerja disetujui"),
    ("ats.offer_created", "Penawaran kerja dibuat"),
    ("ats.offer_declined", "Penawaran kerja ditolak kandidat"),
    ("ats.offer_downloaded", "Surat penawaran kerja diunduh"),
    ("ats.offer_expired", "Penawaran kerja kedaluwarsa"),
    ("ats.offer_no_response", "Penawaran kerja tanpa jawaban"),
    ("ats.offer_rejected", "Penawaran kerja ditolak penyetuju"),
    ("ats.offer_sent", "Penawaran kerja dikirim"),
    ("ats.offer_submitted", "Penawaran kerja diajukan untuk persetujuan"),
    ("ats.offer_updated", "Penawaran kerja diubah"),
    ("ats.offer_withdrawn", "Penawaran kerja ditarik"),
    ("ats.onboarding_evidence_viewed", "Bukti orientasi dilihat"),
    ("ats.onboarding_task_assigned", "Tugas orientasi ditugaskan"),
    ("ats.onboarding_task_completed", "Tugas orientasi diselesaikan"),
    ("ats.onboarding_task_escalated", "Tugas orientasi dieskalasi"),
    ("ats.onboarding_template_removed", "Templat orientasi dihapus"),
    ("ats.onboarding_template_saved", "Templat orientasi disimpan"),
    ("ats.report_exported", "Laporan rekrutmen diekspor"),
    ("ats.requisition_approved", "Permintaan tenaga kerja disetujui"),
    ("ats.requisition_cancelled", "Permintaan tenaga kerja dibatalkan"),
    ("ats.requisition_closed", "Permintaan tenaga kerja ditutup"),
    ("ats.requisition_created", "Permintaan tenaga kerja dibuat"),
    ("ats.requisition_filled", "Permintaan tenaga kerja terpenuhi"),
    (
        "ats.requisition_headcount_changed",
        "Jumlah posisi permintaan tenaga kerja diubah",
    ),
    ("ats.requisition_held", "Permintaan tenaga kerja ditahan"),
    (
        "ats.requisition_hire_recorded",
        "Penerimaan pada permintaan tenaga kerja dicatat",
    ),
    ("ats.requisition_opened", "Permintaan tenaga kerja dibuka"),
    ("ats.requisition_rejected", "Permintaan tenaga kerja ditolak"),
    ("ats.requisition_resumed", "Permintaan tenaga kerja dilanjutkan"),
    (
        "ats.requisition_seat_returned",
        "Posisi dikembalikan ke permintaan tenaga kerja",
    ),
    ("ats.requisition_submitted", "Permintaan tenaga kerja diajukan"),
    ("ats.requisition_updated", "Permintaan tenaga kerja diubah"),
    (
        "ats.retention_settings_saved",
        "Pengaturan masa simpan rekrutmen disimpan",
    ),
    ("ats.scorecard_submitted", "Kartu penilaian wawancara dikirim"),
    ("ats.source_cost_recorded", "Biaya sumber kandidat dicatat"),
    ("ats.source_cost_removed", "Biaya sumber kandidat dihapus"),
    ("ats.stage_added", "Tahap rekrutmen ditambahkan"),
    ("ats.stage_removed", "Tahap rekrutmen dihapus"),
    ("ats.stage_renamed", "Tahap rekrutmen diganti nama"),
    ("ats.stages_reordered", "Urutan tahap rekrutmen diubah"),
    ("attendance.clocked_in", "Absen masuk"),
    ("attendance.clocked_out", "Absen pulang"),
    ("attendance.correction_approved", "Koreksi absensi disetujui"),
    ("attendance.correction_rejected", "Koreksi absensi ditolak"),
    ("attendance.correction_requested", "Koreksi absensi diajukan"),
    ("attendance.correction_withdrawn", "Koreksi absensi ditarik"),
    ("attendance.evidence_purged", "Bukti absensi dibersihkan"),
    ("attendance.evidence_viewed", "Bukti absensi dilihat"),
    ("attendance.face_enrolled", "Wajah karyawan didaftarkan"),
    ("attendance.face_removed", "Data wajah karyawan dihapus"),
    ("attendance.holiday_added", "Hari libur ditambahkan"),
    ("attendance.holiday_removed", "Hari libur dihapus"),
    ("attendance.kiosk_added", "Kios absensi ditambahkan"),
    ("attendance.kiosk_archived", "Kios absensi diarsipkan"),
    ("attendance.kiosk_changed", "Kios absensi diubah"),
    ("attendance.kiosk_token_renewed", "Token kios absensi diperbarui"),
    ("attendance.log_imported", "Log mesin absensi diimpor"),
    ("attendance.log_profile_removed", "Profil log absensi dihapus"),
    ("attendance.log_profile_saved", "Profil log absensi disimpan"),
    ("attendance.machine_added", "Mesin absensi ditambahkan"),
    ("attendance.machine_archived", "Mesin absensi diarsipkan"),
    ("attendance.machine_changed", "Mesin absensi diubah"),
    (
        "attendance.machine_resend_asked",
        "Pengiriman ulang data mesin absensi diminta",
    ),
    ("attendance.networks_saved", "Jaringan absensi disimpan"),
    ("attendance.pin_set", "PIN absensi ditetapkan"),
    ("attendance.punch_approved", "Ketukan absensi disetujui"),
    ("attendance.punch_rejected", "Ketukan absensi ditolak"),
    ("attendance.punch_released", "Ketukan absensi dilepas"),
    ("attendance.punches_purged", "Ketukan absensi dibersihkan"),
    ("attendance.recap_exported", "Rekap absensi diekspor"),
    ("attendance.retention_changed", "Masa simpan absensi diubah"),
    ("attendance.roster_removed", "Roster dihapus"),
    ("attendance.roster_set", "Roster ditetapkan"),
    ("attendance.selfie_viewed", "Foto selfie absensi dilihat"),
    ("attendance.selfies_purged", "Foto selfie absensi dibersihkan"),
    ("attendance.shift_archived", "Shift diarsipkan"),
    ("attendance.shift_saved", "Shift disimpan"),
    ("attendance.site_archived", "Lokasi kerja diarsipkan"),
    ("attendance.site_assigned", "Lokasi kerja ditugaskan"),
    ("attendance.site_saved", "Lokasi kerja disimpan"),
    ("attendance.site_unassigned", "Penugasan lokasi kerja dicabut"),
    ("attendance.swap_agreed", "Tukar shift disepakati"),
    ("attendance.swap_approved", "Tukar shift disetujui"),
    ("attendance.swap_asked", "Tukar shift diminta"),
    ("attendance.swap_cancelled", "Tukar shift dibatalkan"),
    ("attendance.swap_declined", "Tukar shift ditolak rekan"),
    ("attendance.swap_rejected", "Tukar shift ditolak atasan"),
    ("attendance.work_week_saved", "Pekan kerja disimpan"),
    ("audit.correction_recorded", "Catatan koreksi jejak audit ditulis"),
    ("audit.legal_hold_placed", "Penahanan hukum jejak audit dipasang"),
    ("audit.legal_hold_released", "Penahanan hukum jejak audit dilepas"),
    ("audit.retention_set", "Masa simpan jejak audit ditetapkan"),
    ("cash_advance.approved", "Kasbon disetujui"),
    ("cash_advance.cancelled", "Kasbon dibatalkan"),
    ("cash_advance.deduction_reversed", "Potongan kasbon dibatalkan"),
    ("cash_advance.disbursed", "Kasbon dicairkan"),
    ("cash_advance.installment_postponed", "Cicilan kasbon ditunda"),
    ("cash_advance.installment_waived", "Cicilan kasbon dihapuskan"),
    ("cash_advance.policy_saved", "Kebijakan kasbon disimpan"),
    ("cash_advance.rejected", "Kasbon ditolak"),
    ("cash_advance.requested", "Kasbon diajukan"),
    ("cash_advance.settled", "Kasbon dilunasi"),
    ("cash_advance.settled_early", "Kasbon dilunasi lebih awal"),
    ("earned_wage.closed", "Penarikan upah lebih awal ditutup"),
    ("earned_wage.confirmed", "Penarikan upah lebih awal dikonfirmasi"),
    (
        "earned_wage.consent_given",
        "Persetujuan penarikan upah lebih awal diberikan",
    ),
    ("earned_wage.exposure_exported", "Eksposur upah lebih awal diekspor"),
    ("earned_wage.failed", "Penarikan upah lebih awal gagal"),
    ("earned_wage.paid", "Penarikan upah lebih awal dibayarkan"),
    ("earned_wage.policy_saved", "Kebijakan upah lebih awal disimpan"),
    ("earned_wage.repaid", "Penarikan upah lebih awal dilunasi"),
    ("earned_wage.repayment_postponed", "Pelunasan upah lebih awal ditunda"),
    ("earned_wage.repayment_reversed", "Pelunasan upah lebih awal dibatalkan"),
    ("earned_wage.repayment_waived", "Pelunasan upah lebih awal dihapuskan"),
    ("earned_wage.requested", "Penarikan upah lebih awal diajukan"),
    (
        "earned_wage.status_checked",
        "Status penarikan upah lebih awal diperiksa ke penyedia",
    ),
    ("earned_wage.unknown", "Hasil penarikan upah lebih awal belum diketahui"),
    ("employee.access_invited", "Karyawan diundang masuk"),
    (
        "employee.access_revocation_requested",
        "Pencabutan akses karyawan diminta",
    ),
    ("employee.account_linked", "Akun karyawan ditautkan"),
    ("employee.account_unlinked", "Akun karyawan dilepas tautannya"),
    ("employee.asset_handed_over", "Aset diserahkan ke karyawan"),
    ("employee.asset_registered", "Aset didaftarkan"),
    ("employee.asset_returned", "Aset dikembalikan"),
    ("employee.asset_updated", "Aset diubah"),
    ("employee.created", "Karyawan ditambahkan"),
    ("employee.deleted", "Karyawan dihapus"),
    ("employee.document_deleted", "Dokumen karyawan dihapus"),
    ("employee.document_downloaded", "Dokumen karyawan diunduh"),
    ("employee.document_uploaded", "Dokumen karyawan diunggah"),
    ("employee.employment_approved", "Perubahan kepegawaian disetujui"),
    (
        "employee.employment_change_cancelled",
        "Perubahan kepegawaian dibatalkan",
    ),
    ("employee.employment_recorded", "Perubahan kepegawaian dicatat"),
    ("employee.employment_rejected", "Perubahan kepegawaian ditolak"),
    ("employee.exported", "Data karyawan diekspor"),
    ("employee.identity_export_approved", "Ekspor identitas disetujui"),
    ("employee.identity_export_rejected", "Ekspor identitas ditolak"),
    ("employee.identity_export_requested", "Ekspor identitas diminta"),
    ("employee.identity_exported", "Berkas identitas karyawan diunduh"),
    ("employee.identity_updated", "Identitas karyawan diubah"),
    ("employee.identity_viewed", "Identitas karyawan dilihat"),
    ("employee.imported", "Karyawan diimpor"),
    ("employee.offboarding_ticked", "Daftar periksa keluar dicentang"),
    (
        "employee.offboarding_unticked",
        "Daftar periksa keluar dicabut centangnya",
    ),
    ("employee.updated", "Data karyawan diubah"),
    ("employees.records_purged", "Catatan karyawan dibersihkan"),
    ("employees.retention_changed", "Masa simpan data karyawan diubah"),
    ("integrations.dead_letter_discarded", "Antrean gagal integrasi dibuang"),
    (
        "integrations.dead_letter_resent",
        "Antrean gagal integrasi dikirim ulang",
    ),
    ("integrations.delivery_failed", "Pengiriman ke sistem luar gagal"),
    (
        "integrations.delivery_resent",
        "Pengiriman ke sistem luar dikirim ulang",
    ),
    ("integrations.endpoint_saved", "Titik tujuan integrasi disimpan"),
    ("integrations.endpoint_tested", "Titik tujuan integrasi diuji"),
    ("integrations.inbox_dead", "Webhook masuk gagal diproses"),
    ("integrations.incident_acknowledged", "Insiden integrasi ditanggapi"),
    ("integrations.incident_mitigated", "Dampak insiden integrasi ditahan"),
    ("integrations.incident_opened", "Insiden integrasi dibuka"),
    ("integrations.incident_resolved", "Insiden integrasi dipulihkan"),
    ("integrations.reader_saved", "Pembaca integrasi disimpan"),
    ("integrations.receipt_sent", "Tanda terima integrasi dikirim"),
    (
        "integrations.reconciliation_redelivered",
        "Event yang kurang di penerima dikirim ulang",
    ),
    ("integrations.reconciliation_run", "Rekonsiliasi event dijalankan"),
    (
        "integrations.retention_purged",
        "Catatan integrasi yang sudah lewat masa simpan dibuang",
    ),
    (
        "integrations.sla_targets_set",
        "Target layanan insiden integrasi diatur",
    ),
    ("integrations.subscription_activated", "Langganan webhook diaktifkan"),
    (
        "integrations.subscription_deactivated",
        "Langganan webhook dinonaktifkan",
    ),
    ("integrations.subscription_saved", "Langganan webhook disimpan"),
    (
        "integrations.subscription_secret_rotated",
        "Rahasia langganan webhook diputar",
    ),
    ("integrations.webhook_failed", "Pengiriman webhook gagal"),
    ("integrations.webhook_resent", "Pengiriman webhook dikirim ulang"),
    ("leave.accrued", "Hak cuti bertambah"),
    ("leave.approved", "Cuti disetujui"),
    ("leave.attachment_viewed", "Lampiran cuti dilihat"),
    ("leave.cancelled", "Cuti dibatalkan"),
    ("leave.collective_declared", "Cuti bersama ditetapkan"),
    ("leave.collective_withdrawn", "Cuti bersama dicabut"),
    ("leave.granted", "Saldo cuti diberikan"),
    ("leave.rejected", "Cuti ditolak"),
    ("leave.requested", "Cuti diajukan"),
    ("leave.type_archived", "Jenis cuti diarsipkan"),
    ("leave.type_saved", "Jenis cuti disimpan"),
    ("lms.attempt_granted", "Percobaan kuis tambahan diberikan"),
    ("lms.certificate_downloaded", "Sertifikat pembelajaran diunduh"),
    ("lms.certificate_issued", "Sertifikat pembelajaran diterbitkan"),
    ("lms.content_changed", "Isi kursus diubah"),
    ("lms.course_archived", "Kursus diarsipkan"),
    ("lms.course_assigned", "Kursus ditugaskan"),
    ("lms.course_completed", "Kursus diselesaikan"),
    ("lms.course_created", "Kursus dibuat"),
    ("lms.course_removed", "Kursus dihapus"),
    ("lms.course_restored", "Kursus dipulihkan"),
    ("lms.course_updated", "Kursus diubah"),
    ("lms.deadline_reminded", "Pengingat tenggat kursus dikirim"),
    ("lms.draft_discarded", "Draf kursus dibuang"),
    ("lms.enrollment_cancelled", "Pendaftaran kursus dibatalkan"),
    ("lms.enrollments_moved", "Pendaftaran kursus dipindahkan"),
    ("lms.overdue_escalated", "Kursus terlambat dieskalasi"),
    ("lms.question_archived", "Soal diarsipkan"),
    ("lms.question_created", "Soal dibuat"),
    ("lms.question_restored", "Soal dipulihkan"),
    ("lms.question_updated", "Soal diubah"),
    ("lms.quiz_expired", "Kuis kedaluwarsa"),
    ("lms.quiz_removed", "Kuis dihapus"),
    ("lms.quiz_saved", "Kuis disimpan"),
    ("lms.quiz_started", "Kuis dimulai"),
    ("lms.quiz_submitted", "Kuis dikumpulkan"),
    ("lms.report_exported", "Laporan pembelajaran diekspor"),
    ("lms.rule_added", "Aturan penugasan kursus ditambahkan"),
    ("lms.rule_removed", "Aturan penugasan kursus dihapus"),
    ("lms.version_drafted", "Versi kursus disusun"),
    ("lms.version_published", "Versi kursus diterbitkan"),
    ("notifications.settings_changed", "Pengaturan notifikasi diubah"),
    ("notifications.template_saved", "Templat notifikasi disimpan"),
    ("organization.announcement_published", "Pengumuman diterbitkan"),
    ("organization.announcement_saved", "Pengumuman disimpan"),
    ("organization.announcement_withdrawn", "Pengumuman ditarik"),
    ("organization.delegated", "Wewenang didelegasikan"),
    ("organization.delegation_revoked", "Delegasi wewenang dicabut"),
    ("organization.department_archived", "Departemen diarsipkan"),
    ("organization.department_saved", "Departemen disimpan"),
    ("organization.line_approved", "Garis atasan disetujui"),
    ("organization.line_ended", "Garis atasan diakhiri"),
    ("organization.line_proposed", "Garis atasan diusulkan"),
    ("organization.line_rejected", "Garis atasan ditolak"),
    ("organization.line_withdrawn", "Usulan garis atasan ditarik"),
    ("organization.position_archived", "Posisi diarsipkan"),
    ("organization.position_saved", "Posisi disimpan"),
    ("organization.time_zone_changed", "Zona waktu organisasi diubah"),
    ("overtime.approved", "Lembur disetujui"),
    ("overtime.cancelled", "Lembur dibatalkan"),
    ("overtime.rejected", "Lembur ditolak"),
    ("overtime.requested", "Lembur diajukan"),
    ("overtime.rules_saved", "Aturan lembur disimpan"),
    ("payroll.cutoff_acknowledged", "Penerimaan periode gaji diakui"),
    ("payroll.cutoff_exported", "Periode gaji diserahkan ke akuntansi"),
    ("payroll.cutoff_locked", "Periode gaji dikunci"),
    ("payroll.cutoff_prepared", "Periode gaji disiapkan"),
    ("payroll.cutoff_reopened", "Periode gaji dibuka kembali"),
    ("payroll.deliveries_queued", "Pengiriman periode gaji diantre"),
    ("payroll.delivery_failed", "Pengiriman gaji ke akuntansi gagal"),
    ("payroll.exception_resolved", "Pengecualian gaji diselesaikan"),
    ("payroll.export_mismatched", "Ekspor gaji tidak cocok dengan akuntansi"),
    ("payroll.exported", "Data gaji diekspor"),
    ("payroll.payslip_viewed", "Slip gaji dilihat"),
    ("payroll.salary_recorded", "Gaji karyawan dicatat"),
    ("payroll.settings_saved", "Pengaturan gaji disimpan"),
    ("payroll.withholding_exported", "Bukti potong pajak diekspor"),
    ("performance.action_item_created", "Butir tindak lanjut dibuat"),
    (
        "performance.action_item_status_changed",
        "Status butir tindak lanjut diubah",
    ),
    ("performance.action_item_updated", "Butir tindak lanjut diubah"),
    ("performance.calibration_viewed", "Kalibrasi penilaian dilihat"),
    ("performance.checkin_recorded", "Check-in kinerja dicatat"),
    ("performance.committee_appointed", "Komite kalibrasi ditunjuk"),
    ("performance.committee_dismissed", "Komite kalibrasi diberhentikan"),
    ("performance.competency_archived", "Kompetensi diarsipkan"),
    ("performance.competency_saved", "Kompetensi disimpan"),
    ("performance.cycle_advanced", "Siklus kinerja dimajukan"),
    (
        "performance.cycle_competencies_saved",
        "Kompetensi siklus kinerja disimpan",
    ),
    ("performance.cycle_created", "Siklus kinerja dibuat"),
    ("performance.cycle_removed", "Siklus kinerja dihapus"),
    ("performance.cycle_updated", "Siklus kinerja diubah"),
    ("performance.evidence_viewed", "Bukti kinerja dilihat"),
    ("performance.feedback_given", "Umpan balik diberikan"),
    ("performance.feedback_removed", "Umpan balik dihapus"),
    ("performance.goal_created", "Sasaran kinerja dibuat"),
    ("performance.goal_removed", "Sasaran kinerja dihapus"),
    ("performance.goal_updated", "Sasaran kinerja diubah"),
    ("performance.meeting_scheduled", "Pertemuan kinerja dijadwalkan"),
    ("performance.meeting_status_changed", "Status pertemuan kinerja diubah"),
    ("performance.meeting_updated", "Pertemuan kinerja diubah"),
    (
        "performance.participant_manager_changed",
        "Atasan peserta penilaian diubah",
    ),
    ("performance.participant_removed", "Peserta penilaian dikeluarkan"),
    ("performance.participants_added", "Peserta penilaian ditambahkan"),
    ("performance.peer_approved", "Penilai sejawat disetujui"),
    ("performance.peer_rejected", "Penilai sejawat ditolak"),
    ("performance.peer_withdrawn", "Penilai sejawat ditarik"),
    ("performance.peers_proposed", "Penilai sejawat diusulkan"),
    ("performance.plan_approved", "Rencana kinerja disetujui"),
    ("performance.plan_returned", "Rencana kinerja dikembalikan"),
    ("performance.plan_submitted", "Rencana kinerja diajukan"),
    ("performance.potential_rated", "Potensi karyawan dinilai"),
    ("performance.private_note_saved", "Catatan pribadi kinerja disimpan"),
    ("performance.report_exported", "Laporan kinerja diekspor"),
    ("performance.result_acknowledged", "Hasil kinerja diakui karyawan"),
    ("performance.result_calibrated", "Hasil kinerja dikalibrasi"),
    ("performance.result_viewed", "Hasil kinerja dilihat"),
    ("performance.results_published", "Hasil kinerja diterbitkan"),
    ("performance.review_submitted", "Penilaian kinerja dikirim"),
    ("performance.reviewer_changed", "Penilai kinerja diganti"),
    ("performance.reviews_closed", "Penilaian kinerja ditutup"),
    ("performance.reviews_opened", "Penilaian kinerja dibuka"),
    ("profile.change_approved", "Perubahan profil disetujui"),
    ("profile.change_cancelled", "Perubahan profil dibatalkan"),
    ("profile.change_rejected", "Perubahan profil ditolak"),
    ("profile.change_requested", "Perubahan profil diajukan"),
    ("profile.updated", "Profil diperbarui"),
    (
        "reconciliation.compared",
        "Daftar dibandingkan dengan data aplikasi ini",
    ),
    ("reconciliation.issue_assigned", "Selisih rekonsiliasi ditugaskan"),
    ("reconciliation.issue_resolved", "Selisih rekonsiliasi diselesaikan"),
    ("reimbursement.amount_adjusted", "Jumlah penggantian biaya disesuaikan"),
    ("reimbursement.approved", "Penggantian biaya disetujui"),
    ("reimbursement.cancelled", "Penggantian biaya dibatalkan"),
    (
        "reimbursement.category_archived",
        "Kategori penggantian biaya diarsipkan",
    ),
    ("reimbursement.category_saved", "Kategori penggantian biaya disimpan"),
    ("reimbursement.paid", "Penggantian biaya dibayar"),
    (
        "reimbursement.payment_reversed",
        "Pembayaran penggantian biaya dibatalkan",
    ),
    ("reimbursement.receipt_read", "Struk penggantian biaya dibaca otomatis"),
    ("reimbursement.receipt_viewed", "Struk penggantian biaya dilihat"),
    ("reimbursement.rejected", "Penggantian biaya ditolak"),
    ("reimbursement.requested", "Penggantian biaya diajukan"),
    ("signature.declined", "Tanda tangan dokumen ditolak"),
    ("signature.discarded", "Permintaan tanda tangan dibuang"),
    ("signature.requested", "Tanda tangan dokumen diminta"),
    ("signature.sent", "Dokumen dikirim untuk ditandatangani"),
    ("signature.signed", "Dokumen ditandatangani"),
    ("signature.template_removed", "Templat dokumen dihapus"),
    ("signature.template_saved", "Templat dokumen disimpan"),
    ("statutory.defaults_loaded", "Tarif wajib bawaan dimuat"),
    ("statutory.employee_saved", "Profil pajak karyawan disimpan"),
    ("statutory.rates_added", "Tarif wajib ditambahkan"),
    ("statutory.settings_saved", "Pengaturan iuran wajib disimpan"),
    ("statutory.thr_added", "THR ditambahkan"),
    ("statutory.thr_removed", "THR dihapus"),
];

/// Where the table says the action is, if it does.
fn entry(action: &str) -> Option<&'static (&'static str, &'static str)> {
    LABELS
        .binary_search_by_key(&action, |(name, _)| name)
        .ok()
        .map(|at| &LABELS[at])
}

/// What an action is, by its exceptions and then its verb. An action the table does not know has none:
/// the verb alone does not make a name an action of a domain.
pub fn category_of(action: &str) -> Option<Category> {
    // Only what the table lists is an action; the rules say which kind.
    entry(action)?;
    if let Some((_, category)) = EXCEPTIONS.iter().find(|(name, _)| *name == action) {
        return Some(*category);
    }
    let (domain, name) = action.split_once('.')?;
    match domain {
        "integrations" => return Some(Category::Integration),
        "access" => return Some(Category::Security),
        _ => {}
    }
    let verb = name.rsplit('_').next()?;

    VERBS
        .iter()
        .find(|(_, verbs)| verbs.contains(&verb))
        .map(|(category, _)| *category)
}

/// What the action is called, in Indonesian.
pub fn label_of(action: &str) -> Option<&'static str> {
    entry(action).map(|(_, label)| *label)
}

pub fn classify(action: &str) -> Option<Classified> {
    Some(Classified {
        category: category_of(action)?,
        label: label_of(action)?,
        sensitive: is_sensitive(action),
    })
}

/// Every action the taxonomy knows, sorted.
pub fn known_actions() -> Vec<&'static str> {
    LABELS.iter().map(|(action, _)| *action).collect()
}

/// The actions of a kind, sorted.
pub fn actions_of(category: Category) -> Vec<&'static str> {
    LABELS
        .iter()
        .map(|(action, _)| *action)
        .filter(|action| category_of(action) == Some(category))
        .collect()
}

/// Whether `employees` counts the action as sensitive.
pub fn is_sensitive(action: &str) -> bool {
    SENSITIVE_ACTIONS.contains(&action) || SENSITIVE_ELSEWHERE.contains(&action)
}

/// An export with rows of sensitive kind that did not go through a gate: the finding "belum melalui
/// gerbang". Only a file handed out can be one.
pub fn leaves_without_gate(action: &str) -> bool {
    category_of(action) == Some(Category::Export)
        && (is_sensitive(action) || SENSITIVE_EXPORTS_ALSO.contains(&action))
        && !GATED_EXPORTS.contains(&action)
}

/// The keys of `meta` that say nothing about a person, whatever the action: what changed, how many,
/// in which form, of what kind. Names, numbers of identity, amounts and free text are never among them.
const COMMON_META_KEYS: &[&str] = &[
    "changed",
    "class",
    "count",
    "dataset",
    "fields",
    "format",
    "kind",
    "kinds",
    "metric",
    "row_count",
    "rows",
    "status",
    "version",
    "version_id",
];

/// What `analytics` writes besides: ids of its own rows and the shape of a report, not its name.
const ANALYTICS_META_KEYS: &[&str] = &[
    "as_of",
    "certification",
    "changed",
    "class",
    "count",
    "dataset",
    "export",
    "fields",
    "format",
    "kind",
    "kinds",
    "metric",
    "needs_approval",
    "report",
    "report_id",
    "report_version",
    "row_count",
    "rows",
    "rows_read",
    "run",
    "run_id",
    "status",
    "version",
    "version_id",
    "visibility",
];

/// Actions that say for themselves which keys they write. The reasons written beside a note or a hold
/// are in their own tables, never in the trail.
const META_KEYS: &[(&str, &[&str])] = &[
    ("analytics.anomaly_acknowledged", &["finding", "rule"]),
    ("analytics.anomaly_dismissed", &["finding", "rule"]),
    ("audit.correction_recorded", &["audit_event_id", "kind"]),
    ("audit.legal_hold_placed", &["hold_id", "scope"]),
    ("audit.legal_hold_released", &["hold_id", "scope"]),
    ("audit.retention_set", &["category", "previous", "years"]),
    (
        "integrations.dead_letter_discarded",
        &["event", "item", "reference", "source"],
    ),
    (
        "integrations.dead_letter_resent",
        &["event", "item", "reference", "source"],
    ),
    ("integrations.inbox_dead", &["attempts", "consumer", "event_id"]),
    ("integrations.incident_acknowledged", &["severity"]),
    ("integrations.incident_mitigated", &["severity"]),
    ("integrations.incident_opened", &["automatic", "kind", "severity"]),
    ("integrations.incident_resolved", &["severity"]),
    (
        "integrations.reconciliation_redelivered",
        &["created", "requeued", "skipped", "subscription", "waiting"],
    ),
    (
        "integrations.reconciliation_run",
        &[
            "duplicates",
            "from",
            "kind",
            "matched",
            "missing",
            "orphans",
            "published",
            "received",
            "recreated",
            "subscription",
            "to",
            "unknown",
        ],
    ),
    (
        "integrations.retention_purged",
        &[
            "dead_letter_actions",
            "inbox_events",
            "reconciliation_runs",
            "resolved_incidents",
            "webhook_deliveries",
        ],
    ),
    (
        "integrations.sla_targets_set",
        &["respond_minutes", "restore_minutes", "severity"],
    ),
    ("integrations.subscription_activated", &["subscription"]),
    ("integrations.subscription_deactivated", &["subscription"]),
    (
        "integrations.subscription_saved",
        &[
            "active",
            "classes",
            "created",
            "host",
            "patterns",
            "ref_kind",
            "subscription",
        ],
    ),
    (
        "integrations.subscription_secret_rotated",
        &["previous_kind", "ref_kind", "subscription"],
    ),
    (
        "integrations.webhook_failed",
        &["attempts", "event", "event_id", "status", "subscription"],
    ),
    ("integrations.webhook_resent", &["event", "event_id", "subscription"]),
];

/// Which keys of an action's `meta` say nothing about a person and may be shown to a reader of the
/// trail. An action nobody classified has none: nobody knows what its `meta` holds.
pub fn meta_keys(action: &str) -> &'static [&'static str] {
    if entry(action).is_none() {
        return &[];
    }
    if let Some((_, keys)) = META_KEYS.iter().find(|(name, _)| *name == action) {
        return keys;
    }

    if action.starts_with("analytics.") {
        ANALYTICS_META_KEYS
    } else {
        COMMON_META_KEYS
    }
}

/// What a subject points at: `employee:7` is the employee of that number. Anything else is not an
/// object, and is shown as it is.
pub fn object_of(subject: &str) -> Option<Object> {
    let (kind, id) = subject.split_once(':')?;
    let plain = !kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    if !plain || id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    Some(Object {
        kind: kind.to_owned(),
        id: id.parse().ok()?,
    })
}
