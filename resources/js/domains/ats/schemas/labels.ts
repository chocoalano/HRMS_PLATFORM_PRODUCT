import { formatDate, formatRupiah } from '@/shared/lib/format';
import type { CandidateSource, CandidateStatus, ConsentMethod, ImportRow, Match } from '../types/candidate';
import type { HiringReason, Requisition, RequisitionStatus } from '../types/requisition';

export const statusLabels: Record<RequisitionStatus, string> = {
    draft: 'Draf',
    pending: 'Menunggu persetujuan',
    approved: 'Disetujui',
    open: 'Dibuka',
    on_hold: 'Ditahan',
    filled: 'Terpenuhi',
    closed: 'Ditutup',
    cancelled: 'Dibatalkan',
    rejected: 'Ditolak',
};

export const reasonLabels: Record<HiringReason, string> = {
    new_position: 'Posisi baru',
    replacement: 'Pengganti',
    expansion: 'Penambahan tim',
    other: 'Lainnya',
};

export const reasonChoices = (Object.keys(reasonLabels) as HiringReason[]).map((value) => ({
    value,
    label: reasonLabels[value],
}));

/** The badge of a status: filled in while recruitment may act on it. */
export function statusVariant(status: RequisitionStatus): 'default' | 'outline' | 'destructive' {
    if (status === 'rejected') return 'destructive';

    return status === 'approved' || status === 'open' || status === 'filled' ? 'default' : 'outline';
}

/** The pay asked for, a month and gross, for one person. */
export function salaryRange(min: number, max: number): string {
    return min === max ? formatRupiah(min) : `${formatRupiah(min)} – ${formatRupiah(max)}`;
}

export function filledOf(one: Pick<Requisition, 'headcount' | 'hired_count'>): string {
    return `${one.hired_count} dari ${one.headcount} orang dipekerjakan`;
}

/** The tabs above the list. Each status belongs to exactly one, besides "Semua". */
export const listFilters: { value: string; label: string; statuses: RequisitionStatus[] | null }[] = [
    { value: 'all', label: 'Semua', statuses: null },
    { value: 'draft', label: 'Draf', statuses: ['draft'] },
    { value: 'pending', label: 'Menunggu', statuses: ['pending'] },
    { value: 'running', label: 'Berjalan', statuses: ['approved', 'open', 'on_hold'] },
    { value: 'done', label: 'Selesai', statuses: ['filled', 'closed', 'cancelled', 'rejected'] },
];

const inFilter = (filter: string, status: RequisitionStatus) => {
    const statuses = listFilters.find((one) => one.value === filter)?.statuses;

    return !statuses || statuses.includes(status);
};

export function filterCounts(requisitions: Pick<Requisition, 'status'>[]) {
    return listFilters.map(({ value, label }) => ({
        value,
        label,
        count: requisitions.filter((one) => inFilter(value, one.status)).length,
    }));
}

/** Those under a tab whose number, title, position or requester holds what was typed. */
export function narrowed(requisitions: Requisition[], filter: string, query: string): Requisition[] {
    const wanted = query.trim().toLowerCase();

    return requisitions.filter(
        (one) =>
            inFilter(filter, one.status) &&
            (!wanted ||
                [one.number, one.title, one.position_title, one.requester].some((text) =>
                    text.toLowerCase().includes(wanted),
                )),
    );
}

export const sourceLabels: Record<CandidateSource, string> = {
    referral: 'Rekomendasi karyawan',
    job_board: 'Bursa kerja',
    agency: 'Agensi',
    walk_in: 'Datang langsung',
    career_event: 'Pameran karier',
    internal: 'Internal',
    other: 'Lainnya',
};

export const sourceChoices = (Object.keys(sourceLabels) as CandidateSource[]).map((value) => ({
    value,
    label: sourceLabels[value],
}));

export const candidateStatusLabels: Record<CandidateStatus, string> = {
    active: 'Aktif',
    hired: 'Diterima',
    rejected: 'Ditolak',
    withdrawn: 'Mundur',
    anonymized: 'Dianonimkan',
};

export const consentMethodLabels: Record<ConsentMethod, string> = {
    written: 'Tertulis',
    email: 'Surel',
    verbal: 'Lisan',
    uploaded_form: 'Formulir ditandatangani (diunggah)',
};

export const consentMethodChoices = (Object.keys(consentMethodLabels) as ConsentMethod[]).map((value) => ({
    value,
    label: consentMethodLabels[value],
}));

export const matchLabels: Record<Match, string> = {
    email: 'Email sama',
    phone: 'Telepon sama',
    name_birth: 'Nama dan tanggal lahir sama',
};

export const importOutcomeLabels: Record<ImportRow['outcome'], string> = {
    new: 'Baru',
    duplicate: 'Duplikat',
    error: 'Galat',
};

/** Whether the person's data may still be used, in a sentence. */
export function consentState(until: string | null, covers: boolean): string {
    if (!until) return 'Belum ada persetujuan';

    return `Persetujuan ${covers ? 'berlaku sampai' : 'kedaluwarsa'} ${formatDate(until)}`;
}
