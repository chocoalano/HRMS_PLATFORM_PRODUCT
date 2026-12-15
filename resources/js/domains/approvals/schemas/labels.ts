import { formatDateTime } from '@/shared/lib/format';
import type { OnOverdue, Progress, Queue, Subject } from '../types';

export const subjectLabels: Record<Subject, string> = { leave: 'Cuti', overtime: 'Lembur' };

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
