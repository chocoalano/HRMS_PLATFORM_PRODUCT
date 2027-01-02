import { formatDate } from '@/shared/lib/format';
import type {
    AccessState,
    AssetKind,
    DocumentKind,
    EmailProblem,
    EmployeeStatus,
    EmploymentType,
    Gender,
    AssetStatus,
    LetterKind,
    ReconciliationSource,
    SignatureState,
    EmploymentChange,
    Movement,
    OffboardingItem,
    OffboardingLine,
    ProfileField,
    ProfileRequestState,
} from '../types';

/** For pages the server sends no `statuses` to; where it does, its labels are shown. */
export const statusLabels: Record<EmployeeStatus, string> = {
    active: 'Aktif',
    inactive: 'Tidak aktif',
    terminated: 'Berhenti',
    resigned: 'Mengundurkan diri',
    incoming: 'Belum mulai',
};

export const accessLabels: Record<AccessState, string> = {
    none: 'Belum diberi akses',
    invited: 'Diundang',
    active: 'Aktif',
    failed: 'Gagal',
    revoking: 'Mencabut',
    revoked: 'Dicabut',
    revoke_failed: 'Gagal dicabut',
};

export const emailProblemLabels: Record<EmailProblem, string> = {
    missing: 'Lengkapi email',
    duplicate: 'Email ganda',
};

/** For pages the server sends no `genders` to. */
export const genderLabels: Record<Gender, string> = {
    male: 'Laki-laki',
    female: 'Perempuan',
};

/** The identity fields in the order a page lists them. */
export const identityLabels = {
    nik: 'NIK',
    npwp: 'NPWP',
    ptkp_status: 'Status PTKP',
    bpjs_health: 'BPJS Kesehatan',
    bpjs_employment: 'BPJS Ketenagakerjaan',
    bank_name: 'Nama bank',
    bank_account: 'Nomor rekening',
    bank_holder: 'Nama pemilik rekening',
} as const;

export const profileFieldLabels: Record<ProfileField, string> = {
    full_name: 'Nama lengkap',
    birth_date: 'Tanggal lahir',
    gender: 'Jenis kelamin',
    ...identityLabels,
};

export const profileStateLabels: Record<ProfileRequestState, string> = {
    pending: 'Menunggu HR',
    approved: 'Disetujui',
    rejected: 'Ditolak',
    cancelled: 'Dibatalkan',
};

/** The marital and dependant statuses the tax office knows, as the server accepts them. */
export const ptkpStatuses = ['TK/0', 'TK/1', 'TK/2', 'TK/3', 'K/0', 'K/1', 'K/2', 'K/3'];

/** Fields whose change takes a paper to show for it. The server decides; this only says so beforehand. */
export const proofFields: ProfileField[] = [
    'full_name',
    'nik',
    'npwp',
    'ptkp_status',
    'bank_name',
    'bank_account',
    'bank_holder',
];

/** A value of a profile field as a person reads it. */
export function profileValue(field: ProfileField, value: string): string {
    if (field === 'birth_date') {
        return formatDate(value);
    }

    return field === 'gender' ? (genderLabels[value as Gender] ?? value) : value;
}

export const employmentTypeLabels: Record<EmploymentType, string> = {
    permanent: 'Tetap (PKWTT)',
    contract: 'Kontrak (PKWT)',
    probation: 'Masa percobaan',
    intern: 'Magang',
    freelance: 'Pekerja lepas',
};

/** The types whose agreement must say when it ends; a permanent one must not. */
export const endingTypes: EmploymentType[] = ['contract', 'probation', 'intern'];

export const assetKindLabels: Record<AssetKind, string> = {
    laptop: 'Laptop',
    phone: 'Ponsel',
    vehicle: 'Kendaraan',
    access_card: 'Kartu akses',
    other: 'Lainnya',
};

/** Keep in step with `DocumentKind::label` in the server's domain. */
export const documentKindLabels: Record<DocumentKind, string> = {
    ktp: 'KTP',
    npwp: 'NPWP',
    kk: 'Kartu keluarga',
    contract: 'Kontrak kerja',
    sp1: 'Surat peringatan 1',
    sp2: 'Surat peringatan 2',
    sp3: 'Surat peringatan 3',
    kitas: 'KITAS',
    passport: 'Paspor',
    cv: 'Daftar riwayat hidup',
};

export const signatureStateLabels: Record<SignatureState, string> = {
    draft: 'Draf',
    sent: 'Terkirim',
    viewed: 'Dibaca',
    signed: 'Ditandatangani',
    declined: 'Ditolak',
};

export const letterKinds: LetterKind[] = ['contract', 'sp1', 'sp2', 'sp3'];

/** What each `{{…}}` of a template is filled with. Keep in step with `PLACEHOLDERS` on the server. */
export const placeholderLabels: Record<string, string> = {
    full_name: 'nama lengkap',
    nik: 'NIK',
    job_title: 'jabatan',
    start_date: 'tanggal mulai',
    end_date: 'tanggal berakhir',
    salary: 'gaji',
    offer_expires_on: 'batas jawaban offer',
};

export const assetStatusLabels: Record<AssetStatus, string> = {
    available: 'Tersedia',
    assigned: 'Dipegang',
    maintenance: 'Perlu perbaikan',
    lost: 'Hilang',
};

export const movementLabels: Record<Movement, string> = {
    placement: 'Penempatan',
    renewal: 'Perpanjangan',
    permanent: 'Pengangkatan tetap',
    promotion: 'Promosi',
    mutation: 'Mutasi',
    demotion: 'Demosi',
    termination: 'Pemberhentian (PHK)',
    resignation: 'Pengunduran diri',
    correction: 'Koreksi data',
};

/** The movements that end the employment. */
export const exits: Movement[] = ['termination', 'resignation'];

export const changeStateLabels: Record<EmploymentChange['state'], string> = {
    proposed: 'Menunggu persetujuan',
    waiting: 'Disetujui, menunggu tanggal berlaku',
    applied: 'Berlaku',
    rejected: 'Ditolak',
    cancelled: 'Dibatalkan',
};

/** What the history calls each field of a record. */
export const historyFieldLabels: Record<string, string> = {
    employee_number: 'Nomor karyawan',
    full_name: 'Nama lengkap',
    email: 'Email',
    phone: 'Telepon',
    birth_date: 'Tanggal lahir',
    gender: 'Jenis kelamin',
    department: 'Departemen',
    position: 'Jabatan',
    hire_date: 'Tanggal masuk',
    status: 'Status',
    address: 'Alamat',
    branch: 'Cabang',
    deleted: 'Data dihapus',
    ...identityLabels,
};

/** What the access log calls each thing done with confidential data. */
export const accessActionLabels: Record<string, string> = {
    'employee.identity_viewed': 'Membuka nomor identitas',
    'employee.identity_updated': 'Mengubah nomor identitas',
    'employee.identity_exported': 'Mengekspor nomor identitas',
    'employee.identity_export_requested': 'Meminta export nomor identitas',
    'employee.identity_export_approved': 'Menyetujui export nomor identitas',
    'employee.identity_export_rejected': 'Menolak export nomor identitas',
    'employee.exported': 'Mengekspor data karyawan',
    'employee.document_uploaded': 'Mengunggah dokumen',
    'employee.document_downloaded': 'Mengunduh dokumen',
    'employee.document_deleted': 'Menghapus dokumen',
    'payroll.salary_recorded': 'Mencatat gaji',
    'payroll.exported': 'Mengekspor rekap payroll',
    'leave.attachment_viewed': 'Membuka lampiran cuti',
    'attendance.selfie_viewed': 'Membuka foto selfie absensi',
    'attendance.evidence_viewed': 'Membuka bukti koreksi absensi',
    'ats.candidate_viewed': 'Membuka data kandidat',
    'ats.candidate_cv_downloaded': 'Mengunduh CV kandidat',
    'ats.candidate_consent_evidence_viewed': 'Membuka bukti persetujuan kandidat',
    'ats.offer_downloaded': 'Mengunduh surat penawaran',
    'ats.onboarding_evidence_viewed': 'Mengunduh bukti tugas onboarding',
};

export const reconciliationSourceLabels: Record<ReconciliationSource, string> = {
    finance: 'Finance',
    branch: 'Cabang',
};

export const reconciliationFieldLabels: Record<string, string> = {
    full_name: 'Nama lengkap',
    email: 'Email',
    department: 'Departemen',
    position: 'Jabatan',
    status: 'Status',
    missing_in_hrms: 'Tidak ada di {app}',
    missing_in_source: 'Tidak ada di daftar pembanding',
};

export const duplicateLabels = {
    email: 'Email sama',
    phone: 'Nomor telepon sama',
    full_name: 'Nama dan tanggal lahir sama',
} as const;

/** The columns an export may hold, in the order of the file. Keep in step with `COLUMNS` on the server. */
export const exportColumns = [
    'employee_number',
    'full_name',
    'email',
    'phone',
    'birth_date',
    'gender',
    'department',
    'position',
    'hire_date',
    'status',
    'address',
    'employment_type',
    'contract_end',
].map((value) => ({
    value,
    label:
        { employment_type: 'Jenis hubungan kerja', contract_end: 'Akhir kontrak' }[value] ??
        historyFieldLabels[value] ??
        value,
}));

export const offboardingLabels: Record<OffboardingItem, string> = {
    assets: 'Aset perusahaan dikembalikan',
    access: 'Akses masuk aplikasi dicabut',
    reports: 'Bawahannya sudah punya atasan baru',
    payroll: 'Gaji terakhir ditandai untuk payroll',
    handover: 'Serah terima pekerjaan selesai',
    retention: 'Masa simpan datanya sudah ditetapkan',
};

/** What to do about one that is not settled, and what is still open. */
export function offboardingHint(line: OffboardingLine): string {
    switch (line.key) {
        case 'assets':
            return `${line.remaining ?? 0} aset belum kembali. Catat pengembaliannya di bagian Aset perusahaan.`;
        case 'access':
            return 'Akses belum tercabut. Cabut di bagian Akses masuk.';
        case 'reports':
            return `${line.remaining ?? 0} orang masih melapor kepadanya. Tetapkan atasan baru di Organisasi.`;
        case 'payroll':
            return 'Tandai setelah payroll tahu ini gaji terakhirnya.';
        case 'handover':
            return 'Tandai setelah pekerjaannya sudah diserahkan.';
        case 'retention':
            return 'Tandai setelah jangka waktu penyimpanan datanya diputuskan.';
    }
}
