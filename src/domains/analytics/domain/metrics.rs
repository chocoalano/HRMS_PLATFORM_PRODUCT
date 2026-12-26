//! The catalog of metrics, in code: what each one is called, how it is figured, where it is read
//! from and who answers for it. A tenant decides only which version it certified; the formula is
//! released, reviewed and tested like any other behaviour.

use serde::Serialize;

use super::audience::Audience;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricKey {
    Headcount,
    Joiners,
    Leavers,
    TurnoverRate,
    TurnoverVoluntaryRate,
    TurnoverInvoluntaryRate,
    WorkforceDemographics,
    LateRate,
    AbsenceRate,
    OvertimeHours,
    OvertimeCost,
    LeaveDaysTaken,
    LeaveBalanceDays,
    PayrollGrossTotal,
    PayrollVariance,
    TimeToHire,
    OfferAcceptanceRate,
    FunnelConversion,
    GoalCompletion,
    ReviewCompletion,
    CourseCompletionRate,
    LearningHours,
}

impl MetricKey {
    pub const ALL: [Self; 22] = [
        Self::Headcount,
        Self::Joiners,
        Self::Leavers,
        Self::TurnoverRate,
        Self::TurnoverVoluntaryRate,
        Self::TurnoverInvoluntaryRate,
        Self::WorkforceDemographics,
        Self::LateRate,
        Self::AbsenceRate,
        Self::OvertimeHours,
        Self::OvertimeCost,
        Self::LeaveDaysTaken,
        Self::LeaveBalanceDays,
        Self::PayrollGrossTotal,
        Self::PayrollVariance,
        Self::TimeToHire,
        Self::OfferAcceptanceRate,
        Self::FunnelConversion,
        Self::GoalCompletion,
        Self::ReviewCompletion,
        Self::CourseCompletionRate,
        Self::LearningHours,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Headcount => "headcount",
            Self::Joiners => "joiners",
            Self::Leavers => "leavers",
            Self::TurnoverRate => "turnover_rate",
            Self::TurnoverVoluntaryRate => "turnover_voluntary_rate",
            Self::TurnoverInvoluntaryRate => "turnover_involuntary_rate",
            Self::WorkforceDemographics => "workforce_demographics",
            Self::LateRate => "late_rate",
            Self::AbsenceRate => "absence_rate",
            Self::OvertimeHours => "overtime_hours",
            Self::OvertimeCost => "overtime_cost",
            Self::LeaveDaysTaken => "leave_days_taken",
            Self::LeaveBalanceDays => "leave_balance_days",
            Self::PayrollGrossTotal => "payroll_gross_total",
            Self::PayrollVariance => "payroll_variance",
            Self::TimeToHire => "time_to_hire",
            Self::OfferAcceptanceRate => "offer_acceptance_rate",
            Self::FunnelConversion => "funnel_conversion",
            Self::GoalCompletion => "goal_completion",
            Self::ReviewCompletion => "review_completion",
            Self::CourseCompletionRate => "course_completion_rate",
            Self::LearningHours => "learning_hours",
        }
    }

    /// The metric a key names, if the code still has it.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.as_str() == text)
    }
}

/// What kind of figure it is, which decides whether it may be shown before it is certified.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricClass {
    Operational,
    /// Money a payroll pays or costs.
    Payroll,
    /// A figure the company may have to report to an authority.
    Legal,
}

impl MetricClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Operational => "operational",
            Self::Payroll => "payroll",
            Self::Legal => "legal",
        }
    }

    /// Money and the law are certified against a figure the company already holds, and say which.
    pub const fn needs_validation_note(self) -> bool {
        !matches!(self, Self::Operational)
    }
}

/// How much of a person a figure gives away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    /// A count or an amount of time.
    Internal,
    /// About people, but not their money or their assessment.
    Confidential,
    /// Money, or how someone was assessed.
    Sensitive,
}

/// Who answers for a metric until the tenant names a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerRole {
    Hr,
    Finance,
    Learning,
    Recruitment,
}

/// What the figure is made of, which is how its small cells are told from the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Aggregate {
    Count,
    Sum,
    Average,
    Ratio,
    Breakdown,
}

/// When what the figure rests on was last settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    /// Read from the source when asked.
    Live,
    /// Read from a payroll period that was locked; a simulation still open is never read.
    LockedPeriod,
}

impl Freshness {
    pub const fn is_locked(self) -> bool {
        matches!(self, Self::LockedPeriod)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MetricDefinition {
    pub key: MetricKey,
    pub name: &'static str,
    /// Raised whenever the formula changes; every tenant's certification starts over.
    pub version: u32,
    pub formula: &'static str,
    /// The dataset the rows are read from, as `domain.name`.
    pub dataset: &'static str,
    pub aggregate: Aggregate,
    pub class: MetricClass,
    pub sensitivity: Sensitivity,
    /// The narrowest view that may see it at all.
    pub floor: Audience,
    pub owner_role: OwnerRole,
    pub freshness: Freshness,
}

#[allow(clippy::too_many_arguments, reason = "one row of the catalog, written out")]
const fn operational(
    key: MetricKey,
    name: &'static str,
    formula: &'static str,
    dataset: &'static str,
    aggregate: Aggregate,
    sensitivity: Sensitivity,
    floor: Audience,
    owner_role: OwnerRole,
) -> MetricDefinition {
    MetricDefinition {
        key,
        name,
        version: 1,
        formula,
        dataset,
        aggregate,
        class: MetricClass::Operational,
        sensitivity,
        floor,
        owner_role,
        freshness: Freshness::Live,
    }
}

impl MetricDefinition {
    /// The same metric at a later version: its formula changed after it was first released, so what a
    /// tenant certified before no longer holds.
    const fn at_version(self, version: u32) -> Self {
        Self { version, ..self }
    }
}

const CATALOG: [MetricDefinition; 22] = [
    operational(
        MetricKey::Headcount,
        "Jumlah karyawan",
        "Karyawan yang sudah mulai bekerja, belum berhenti, dan belum dihapus pada hari terakhir periode. Calon karyawan yang belum mulai tidak dihitung.",
        "employees.roster",
        Aggregate::Count,
        Sensitivity::Internal,
        Audience::Team,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::Joiners,
        "Karyawan baru",
        "Karyawan yang tanggal masuknya jatuh dalam periode.",
        "employees.roster",
        Aggregate::Count,
        Sensitivity::Internal,
        Audience::Team,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::Leavers,
        "Karyawan keluar",
        "Karyawan yang tanggal berhentinya jatuh dalam periode.",
        "employees.roster",
        Aggregate::Count,
        Sensitivity::Internal,
        Audience::Team,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::TurnoverRate,
        "Tingkat turnover",
        "Karyawan yang berhenti dalam periode dibagi rata-rata jumlah karyawan awal dan akhir periode, dikali 100, satu desimal. Sama dengan laporan turnover.",
        "employees.roster",
        Aggregate::Ratio,
        Sensitivity::Internal,
        Audience::Department,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::TurnoverVoluntaryRate,
        "Turnover sukarela",
        "Karyawan yang mengundurkan diri dalam periode dibagi rata-rata jumlah karyawan awal dan akhir periode, dikali 100, satu desimal.",
        "employees.roster",
        Aggregate::Ratio,
        Sensitivity::Confidential,
        Audience::Department,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::TurnoverInvoluntaryRate,
        "Turnover tidak sukarela",
        "Karyawan yang diberhentikan perusahaan dalam periode dibagi rata-rata jumlah karyawan awal dan akhir periode, dikali 100, satu desimal.",
        "employees.roster",
        Aggregate::Ratio,
        Sensitivity::Confidential,
        Audience::Department,
        OwnerRole::Hr,
    ),
    MetricDefinition {
        key: MetricKey::WorkforceDemographics,
        name: "Komposisi tenaga kerja",
        version: 1,
        formula: "Jumlah karyawan pada hari terakhir periode menurut jenis kelamin, kelompok usia, dan masa kerja. Sel dengan orang kurang dari ambang privasi disembunyikan.",
        dataset: "employees.roster",
        aggregate: Aggregate::Breakdown,
        class: MetricClass::Legal,
        sensitivity: Sensitivity::Confidential,
        floor: Audience::Department,
        owner_role: OwnerRole::Hr,
        freshness: Freshness::Live,
    },
    operational(
        MetricKey::LateRate,
        "Tingkat keterlambatan",
        "Hari hadir yang terlambat dibagi hari hadir, dikali 100, per bulan. Terlambat dihitung menurut jam dan zona waktu lokasi absensi masing-masing.",
        "attendance.monthly",
        Aggregate::Ratio,
        Sensitivity::Confidential,
        Audience::Team,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::AbsenceRate,
        "Tingkat mangkir",
        "Hari terjadwal tanpa absen, tanpa cuti yang disetujui, dan bukan hari libur, dibagi hari terjadwal, dikali 100, per bulan.",
        "attendance.monthly",
        Aggregate::Ratio,
        Sensitivity::Confidential,
        Audience::Team,
        OwnerRole::Hr,
    )
    .at_version(2),
    operational(
        MetricKey::OvertimeHours,
        "Jam lembur",
        "Jumlah jam lembur yang disetujui dan jatuh dalam periode.",
        "overtime.monthly",
        Aggregate::Sum,
        Sensitivity::Internal,
        Audience::Team,
        OwnerRole::Hr,
    ),
    MetricDefinition {
        key: MetricKey::OvertimeCost,
        name: "Biaya lembur",
        version: 2,
        formula: "Jumlah upah lembur pada snapshot periode payroll yang sudah dikunci dan berakhir dalam periode. Simulasi yang belum dikunci tidak dihitung.",
        dataset: "payroll.person_figures",
        aggregate: Aggregate::Sum,
        class: MetricClass::Payroll,
        sensitivity: Sensitivity::Sensitive,
        floor: Audience::Company,
        owner_role: OwnerRole::Finance,
        freshness: Freshness::LockedPeriod,
    },
    operational(
        MetricKey::LeaveDaysTaken,
        "Hari cuti diambil",
        "Jumlah hari kerja cuti yang disetujui dan jatuh dalam periode.",
        "leave.requests",
        Aggregate::Sum,
        Sensitivity::Internal,
        Audience::Team,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::LeaveBalanceDays,
        "Saldo cuti",
        "Jumlah saldo cuti, dalam hari, dari karyawan yang masih bekerja pada hari terakhir periode.",
        "leave.balances",
        Aggregate::Sum,
        Sensitivity::Confidential,
        Audience::Team,
        OwnerRole::Hr,
    ),
    MetricDefinition {
        key: MetricKey::PayrollGrossTotal,
        name: "Total gaji bruto",
        version: 1,
        formula: "Jumlah bruto semua baris snapshot periode payroll yang sudah dikunci atau diserahkan. Simulasi yang belum dikunci tidak dihitung.",
        dataset: "payroll.period_figures",
        aggregate: Aggregate::Sum,
        class: MetricClass::Payroll,
        sensitivity: Sensitivity::Sensitive,
        floor: Audience::Company,
        owner_role: OwnerRole::Finance,
        freshness: Freshness::LockedPeriod,
    },
    MetricDefinition {
        key: MetricKey::PayrollVariance,
        name: "Selisih payroll antarperiode",
        version: 1,
        formula: "Bruto periode payroll terkunci dikurangi bruto periode terkunci sebelumnya, dalam rupiah dan persen dari periode sebelumnya.",
        dataset: "payroll.period_figures",
        aggregate: Aggregate::Ratio,
        class: MetricClass::Payroll,
        sensitivity: Sensitivity::Sensitive,
        floor: Audience::Company,
        owner_role: OwnerRole::Finance,
        freshness: Freshness::LockedPeriod,
    },
    operational(
        MetricKey::TimeToHire,
        "Waktu sampai diterima",
        "Rata-rata hari dari permintaan tenaga kerja dibuka sampai pelamar dijadikan karyawan, untuk yang dijadikan karyawan dalam periode. Sama dengan laporan rekrutmen.",
        "ats.pipeline",
        Aggregate::Average,
        Sensitivity::Internal,
        Audience::Company,
        OwnerRole::Recruitment,
    )
    .at_version(2),
    operational(
        MetricKey::OfferAcceptanceRate,
        "Tingkat offer diterima",
        "Offer yang diterima dibagi offer yang diterima, ditolak, kedaluwarsa, atau tanpa jawaban, untuk offer yang dikirim dalam periode, dikali 100. Offer yang masih menunggu atau ditarik tidak dihitung. Sama dengan laporan rekrutmen.",
        "ats.pipeline",
        Aggregate::Ratio,
        Sensitivity::Internal,
        Audience::Company,
        OwnerRole::Recruitment,
    )
    .at_version(2),
    operational(
        MetricKey::FunnelConversion,
        "Konversi pipeline rekrutmen",
        "Untuk tiap tahap pipeline: lamaran yang sampai ke tahap itu dibagi lamaran yang masuk, dikali 100. Tanpa nama dan kontak kandidat.",
        "ats.pipeline",
        Aggregate::Breakdown,
        Sensitivity::Internal,
        Audience::Company,
        OwnerRole::Recruitment,
    ),
    operational(
        MetricKey::GoalCompletion,
        "Penyelesaian target",
        "Target yang disetujui dan tercapai dibagi target yang disetujui dalam siklus kinerja, dikali 100.",
        "performance.goal_progress",
        Aggregate::Ratio,
        Sensitivity::Confidential,
        Audience::Team,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::ReviewCompletion,
        "Penyelesaian penilaian",
        "Penilaian yang sudah dikirim dibagi penilaian yang ditugaskan dalam siklus kinerja, dikali 100. Skor tidak ikut.",
        "performance.review_progress",
        Aggregate::Ratio,
        Sensitivity::Confidential,
        Audience::Team,
        OwnerRole::Hr,
    ),
    operational(
        MetricKey::CourseCompletionRate,
        "Tingkat kursus selesai",
        "Penugasan kursus yang selesai dibagi penugasan kursus yang jatuh tempo atau selesai dalam periode, dikali 100.",
        "lms.enrollments",
        Aggregate::Ratio,
        Sensitivity::Confidential,
        Audience::Team,
        OwnerRole::Learning,
    ),
    operational(
        MetricKey::LearningHours,
        "Jam belajar",
        "Jumlah waktu belajar yang tercatat dalam periode, dalam jam. Sama dengan laporan belajar.",
        "lms.enrollments",
        Aggregate::Sum,
        Sensitivity::Internal,
        Audience::Team,
        OwnerRole::Learning,
    ),
];

pub const fn catalog() -> &'static [MetricDefinition] {
    &CATALOG
}

pub fn definition(key: MetricKey) -> &'static MetricDefinition {
    CATALOG
        .iter()
        .find(|one| one.key == key)
        .expect("every key has a definition; the catalog tests check it")
}
