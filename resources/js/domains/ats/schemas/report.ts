/** Labels of the reports and of what a candidate asks to have removed. */
import { formatDate } from '@/shared/lib/format';
import type { DataRequest, DataRequestKind, Keeping } from '../types/candidate';
import type { RetentionMode } from '../types/report';

export const requestKindLabels: Record<DataRequestKind, string> = {
    withdrawal: 'Mencabut persetujuan',
    erasure: 'Meminta datanya dihapus',
};

export const requestKindChoices = (Object.keys(requestKindLabels) as DataRequestKind[]).map((value) => ({
    value,
    label: requestKindLabels[value],
}));

export function requestState(request: DataRequest): string {
    if (request.state === 'waiting') return 'Menunggu dijalankan';
    const on = request.ended_on ? ` ${formatDate(request.ended_on)}` : '';

    return request.state === 'fulfilled' ? `Dijalankan${on}` : `Dibatalkan${on}`;
}

export const retentionModeLabels: Record<RetentionMode, string> = {
    anonymize: 'Anonimkan',
    delete: 'Hapus',
};

export const retentionModeHints: Record<RetentionMode, string> = {
    anonymize: 'Nama, kontak, berkas, dan catatan dibuang; tahap, sumber, dan tanggal tetap agar laporan benar.',
    delete: 'Catatan kandidat dan lamarannya dihapus seluruhnya; laporan tidak lagi menghitungnya.',
};

/** Until when a record is kept, in a sentence. */
export function keepingSentence(keeping: Keeping, hired: boolean): string {
    if (keeping.requests.some((one) => one.state === 'waiting')) {
        return 'Data ini dibuang pada jalannya retensi berikutnya, paling lambat besok.';
    }
    if (keeping.kept_until) {
        const what = hired ? 'CV, bukti persetujuan, dan catatan disimpan' : 'Data disimpan';

        return `${what} sampai ${formatDate(keeping.kept_until)}.`;
    }

    return hired
        ? 'CV, bukti persetujuan, dan catatan sudah dibuang.'
        : 'Masa simpan mulai dihitung setelah tidak ada lamaran yang berjalan.';
}

/** A number of days, or a dash when nobody was counted. */
export const daysShown = (days: number | null) => (days === null ? '-' : `${days} hari`);
