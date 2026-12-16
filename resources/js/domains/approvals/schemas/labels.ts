import { formatDateTime } from '@/shared/lib/format';
import type { OnOverdue, Progress, Queue, Subject } from '../types';

export const subjectLabels: Record<Subject, string> = {
    leave: 'Cuti',
    overtime: 'Lembur',
    reimbursement: 'Reimbursement',
    cash_advance: 'Kasbon',
    requisition: 'Permintaan tenaga kerja',
    offer: 'Offer di atas anggaran',
};

export const queueLabels: Record<Queue, string> = {
    correction: 'Koreksi absen',
    swap: 'Tukar shift',
    profile_change: 'Perubahan data pribadi',
    employment: 'Perubahan kepegawaian',
    reporting_line: 'Garis pelaporan',
};

export const stateLabels: Record<Progress['state'], string> = {
    pending: 'Menunggu',
    approved: 'Disetujui',
    rejected: 'Ditolak',
    cancelled: 'Dibatalkan',
};

export const overdueChoices: { value: OnOverdue; label: string }[] = [
    { value: 'escalate', label: 'Teruskan ke HR' },
    { value: 'approve', label: 'Setujui otomatis' },
];

/** A requisition has nothing that carries out a yes given by the clock, so none is offered. */
export function overdueChoicesFor(subject: Subject): { value: OnOverdue; label: string }[] {
    return subject === 'requisition' ? overdueChoices.filter((one) => one.value !== 'approve') : overdueChoices;
}

/** One line saying where a request stands. */
export function describeProgress(progress: Progress): string {
    if (progress.state !== 'pending') {
        return progress.note ? `${stateLabels[progress.state]}: ${progress.note}` : stateLabels[progress.state];
    }
    const who = progress.with_finance ? 'Finance' : progress.with_hr ? 'HR' : 'atasan';
    const notes = [
        progress.levels > 1 && `tingkat ${progress.level} dari ${progress.levels}`,
        progress.due_at && `batas ${formatDateTime(progress.due_at)}`,
    ].filter(Boolean);

    return notes.length ? `Menunggu ${who} (${notes.join(', ')})` : `Menunggu ${who}`;
}
