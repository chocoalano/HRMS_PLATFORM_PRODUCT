import type {
    AggregateFn,
    AuditCategory,
    Classification,
    CorrectionKind,
    ExportStatus,
    FieldKind,
    FindingSeverity,
    FindingStatus,
    RunStatusName,
} from '../types';

/** How sensitive a field or a report is, in words. There is no "restricted": a report cannot hold one. */
export const classLabels: Record<Classification, string> = {
    internal: 'Internal',
    confidential: 'Rahasia',
    sensitive: 'Sensitif',
};

export const classHints: Record<Classification, string> = {
    internal: 'Angka agregat, bukan tentang orang tertentu.',
    confidential: 'Baris per orang, di luar uang dan penilaian.',
    sensitive: 'Uang atau penilaian per orang.',
};

export const datasetLabels: Record<string, string> = {
    'employees.roster': 'Daftar karyawan',
    'employees.movements': 'Mutasi karyawan',
    'attendance.monthly': 'Kehadiran bulanan',
    'leave.balances': 'Saldo cuti',
    'leave.requests': 'Pengajuan cuti',
    'overtime.monthly': 'Lembur bulanan',
    'payroll.period_figures': 'Angka payroll per periode',
    'payroll.person_figures': 'Angka payroll per orang',
    'ats.requisitions': 'Permintaan tenaga kerja',
    'ats.pipeline': 'Alur rekrutmen',
    'performance.goal_progress': 'Kemajuan target kinerja',
    'performance.review_progress': 'Kemajuan penilaian kinerja',
    'performance.results': 'Hasil kinerja',
    'lms.enrollments': 'Pendaftaran kursus',
};

export const fieldLabels: Record<string, string> = {
    number: 'Nomor karyawan',
    name: 'Nama',
    department: 'Departemen',
    position: 'Jabatan',
    branch_id: 'Nomor cabang',
    branch: 'Cabang',
    status: 'Status',
    employment_type: 'Jenis hubungan kerja',
    joined_on: 'Tanggal bergabung',
    left_on: 'Tanggal keluar',
    gender: 'Jenis kelamin',
    age: 'Usia',
    tenure_months: 'Masa kerja (bulan)',
    movement: 'Jenis mutasi',
    effective_date: 'Tanggal berlaku',
    month: 'Bulan',
    scheduled_days: 'Hari terjadwal',
    present_days: 'Hari hadir',
    late_days: 'Hari terlambat',
    late_minutes: 'Menit terlambat',
    absent_days: 'Hari tidak hadir',
    exceptions: 'Pengecualian',
    leave_type: 'Jenis cuti',
    balance_halves: 'Saldo (setengah hari)',
    expired_halves: 'Hangus (setengah hari)',
    starts_on: 'Mulai',
    ends_on: 'Selesai',
    days_halves: 'Lama (setengah hari)',
    paid: 'Dibayar',
    requested_on: 'Tanggal pengajuan',
    requests: 'Jumlah pengajuan',
    minutes: 'Menit',
    weighted_units: 'Satuan terbobot',
    period: 'Periode',
    state: 'Keadaan',
    version: 'Versi',
    rule_version: 'Versi aturan',
    employees: 'Jumlah karyawan',
    gross: 'Gaji kotor',
    net: 'Gaji bersih',
    overtime: 'Lembur',
    title: 'Judul',
    headcount: 'Kebutuhan',
    hired: 'Diterima',
    opened_on: 'Dibuka',
    closed_on: 'Ditutup',
    target_on: 'Target',
    requisition_number: 'Nomor permintaan',
    applied_on: 'Tanggal melamar',
    hired_on: 'Tanggal diterima',
    stage: 'Tahap',
    stage_position: 'Urutan tahap',
    ended_here: 'Berhenti di tahap ini',
    offer_status: 'Status penawaran',
    offer_sent_on: 'Penawaran dikirim',
    cycle: 'Siklus',
    plan_status: 'Status rencana',
    goals: 'Jumlah target',
    achieved: 'Tercapai',
    assigned: 'Ditugaskan',
    sent: 'Terkirim',
    score_hundredths: 'Skor (per seratus)',
    box_number: 'Kotak 9-box',
    course: 'Kursus',
    assigned_on: 'Ditugaskan',
    due_on: 'Tenggat',
    completed_on: 'Selesai pada',
    left: 'Sisa',
    seconds: 'Detik belajar',
    score: 'Skor',
    attempts: 'Percobaan',
    count: 'Jumlah baris',
};

/** What a field is called; the name itself when nobody wrote it down. */
export const fieldLabel = (name: string): string => fieldLabels[name] ?? name;

export const datasetLabel = (key: string): string => datasetLabels[key] ?? key;

export const aggregateLabels: Record<AggregateFn, string> = {
    count: 'Jumlah baris',
    sum: 'Jumlah',
    avg: 'Rata-rata',
    min: 'Terkecil',
    max: 'Terbesar',
};

/** What a column is called: a field's name, or `sum_gross` as "Jumlah Gaji kotor". */
export function columnLabel(column: string): string {
    if (fieldLabels[column]) return fieldLabels[column];
    const [fn, ...rest] = column.split('_');
    if (fn && rest.length && fn in aggregateLabels) {
        return `${aggregateLabels[fn as AggregateFn]} ${fieldLabel(rest.join('_'))}`;
    }

    return column;
}

export const kindLabels: Record<FieldKind, string> = {
    bool: 'Ya atau tidak',
    int: 'Angka',
    money: 'Rupiah',
    text: 'Teks',
    date: 'Tanggal',
};

export const runStatusLabels: Record<RunStatusName, string> = {
    queued: 'Menunggu antrean',
    running: 'Sedang berjalan',
    succeeded: 'Selesai',
    failed: 'Gagal',
    expired: 'Berkas kedaluwarsa',
    cancelled: 'Dibatalkan',
};

export const runStatusTones: Record<RunStatusName, 'secondary' | 'default' | 'destructive' | 'outline'> = {
    queued: 'secondary',
    running: 'secondary',
    succeeded: 'default',
    failed: 'destructive',
    expired: 'outline',
    cancelled: 'outline',
};

export const exportStatusLabels: Record<ExportStatus, string> = {
    pending: 'Menunggu persetujuan',
    rejected: 'Ditolak',
    approved: 'Siap diunduh',
    revoked: 'Dicabut',
    expired: 'Kedaluwarsa',
    spent: 'Sudah diunduh',
};

export const exportStatusTones: Record<ExportStatus, 'secondary' | 'default' | 'destructive' | 'outline'> = {
    pending: 'secondary',
    rejected: 'destructive',
    approved: 'default',
    revoked: 'destructive',
    expired: 'outline',
    spent: 'outline',
};

export const audienceLabels: Record<string, string> = {
    company: 'seluruh perusahaan',
    branches: 'cabang yang diizinkan untuk Anda',
    department: 'departemen yang Anda pimpin',
    team: 'tim yang melapor kepada Anda',
    own: 'data Anda sendiri',
};

export const formatLabels: Record<string, string> = { csv: 'CSV', xlsx: 'Excel (XLSX)', pdf: 'PDF' };

export const decisionLabels: Record<string, string> = {
    pending: 'Menunggu',
    approved: 'Disetujui',
    rejected: 'Ditolak',
};

export const kindOfExportLabels: Record<string, string> = {
    identity: 'Identitas karyawan',
    report: 'Laporan khusus',
    domain: 'Ekspor modul',
};

export const certificationLabels: Record<string, string> = {
    certified: 'Bersertifikat',
    uncertified: 'Belum bersertifikat',
};

/** What kind of thing a row of the trail says happened. Keep in step with `Category` in `taxonomy.rs`. */
export const categoryLabels: Record<AuditCategory, string> = {
    change: 'Perubahan',
    decision: 'Keputusan',
    access: 'Akses',
    export: 'Ekspor',
    security: 'Keamanan',
    integration: 'Integrasi',
    system: 'Sistem',
};

export const categoryTones: Record<AuditCategory, 'secondary' | 'default' | 'destructive' | 'outline'> = {
    change: 'secondary',
    decision: 'default',
    access: 'outline',
    export: 'outline',
    security: 'destructive',
    integration: 'secondary',
    system: 'outline',
};

export const correctionKindLabels: Record<CorrectionKind, string> = {
    annotation: 'Catatan',
    supersedes: 'Menggantikan',
};

export const correctionKindHints: Record<CorrectionKind, string> = {
    annotation: 'Menambah keterangan pada baris, misalnya konteks yang tidak tertulis.',
    supersedes: 'Menyatakan bahwa baris ini keliru dan menyebut apa yang benar.',
};

export const severityLabels: Record<FindingSeverity, string> = { low: 'Rendah', medium: 'Sedang', high: 'Tinggi' };

export const severityTones: Record<FindingSeverity, 'secondary' | 'default' | 'destructive' | 'outline'> = {
    low: 'outline',
    medium: 'secondary',
    high: 'destructive',
};

export const findingStatusLabels: Record<FindingStatus, string> = {
    open: 'Terbuka',
    acknowledged: 'Diakui',
    dismissed: 'Diabaikan',
};

/** What the keys of a row's `meta` are called. The server lets through only keys the taxonomy allows. */
export const metaLabels: Record<string, string> = {
    changed: 'Yang diubah',
    class: 'Kelas',
    count: 'Jumlah',
    dataset: 'Dataset',
    fields: 'Bidang',
    format: 'Format',
    kind: 'Jenis',
    kinds: 'Jenis',
    metric: 'Metrik',
    row_count: 'Jumlah baris',
    rows: 'Jumlah baris',
    status: 'Status',
    finding: 'Temuan',
    rule: 'Aturan',
    audit_event_id: 'Baris audit',
    hold_id: 'Penahanan',
    scope: 'Lingkup',
    category: 'Kategori',
    previous: 'Sebelumnya',
    years: 'Tahun',
};

export const hopSourceLabels: Record<'outbox' | 'delivery', string> = {
    outbox: 'Event keluar',
    delivery: 'Pengiriman webhook',
};

export const statusFilterLabels: Record<string, string> = {
    '': 'Semua',
    open: 'Terbuka',
    acknowledged: 'Diakui',
    dismissed: 'Diabaikan',
};

export const personaLabels: Record<'executive' | 'hr' | 'manager', string> = {
    executive: 'Eksekutif',
    hr: 'HR',
    manager: 'Manajer',
};

export const personaHints: Record<'executive' | 'hr' | 'manager', string> = {
    executive: 'Angka utama perusahaan: karyawan, turnover, kehadiran, lembur, payroll, dan rekrutmen.',
    hr: 'Angka Eksekutif ditambah cuti, kinerja, pembelajaran, dan alur rekrutmen.',
    manager: 'Angka tim atau departemen yang Anda pimpin.',
};

export const metricClassLabels: Record<'operational' | 'payroll' | 'legal', string> = {
    operational: 'Operasional',
    payroll: 'Payroll',
    legal: 'Legal',
};

export const metricClassHints: Record<'operational' | 'payroll' | 'legal', string> = {
    operational: 'Tampil walau belum tersertifikasi, dengan label.',
    payroll: 'Uang. Tidak tampil sebagai angka sebelum disertifikasi.',
    legal: 'Angka yang mungkin harus dilaporkan ke otoritas. Tidak tampil sebelum disertifikasi.',
};

export const ownerRoleLabels: Record<string, string> = {
    hr: 'HR',
    finance: 'Keuangan',
    learning: 'L&D',
    recruitment: 'Rekrutmen',
};

export const certificationStateLabels: Record<'draft' | 'certified' | 'retired', string> = {
    draft: 'Draf',
    certified: 'Tersertifikasi',
    retired: 'Dipensiunkan',
};

/** The words for a group of a breakdown, by the dimension and the key the server names it with. */
export const barLabels: Record<string, Record<string, string>> = {
    gender: { female: 'Perempuan', male: 'Laki-laki', unknown: 'Tidak diketahui' },
    age_group: {
        under_25: 'Di bawah 25 tahun',
        '25_34': '25 sampai 34 tahun',
        '35_44': '35 sampai 44 tahun',
        '45_54': '45 sampai 54 tahun',
        '55_plus': '55 tahun ke atas',
        unknown: 'Tidak diketahui',
    },
    tenure: {
        under_1: 'Kurang dari 1 tahun',
        '1_3': '1 sampai 3 tahun',
        '3_5': '3 sampai 5 tahun',
        '5_10': '5 sampai 10 tahun',
        '10_plus': '10 tahun ke atas',
        unknown: 'Tidak diketahui',
    },
};

export const barGroupLabels: Record<string, string> = {
    gender: 'Jenis kelamin',
    age_group: 'Kelompok usia',
    tenure: 'Masa kerja',
    funnel: 'Tahap rekrutmen',
};
