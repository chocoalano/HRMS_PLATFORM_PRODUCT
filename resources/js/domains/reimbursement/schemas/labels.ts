import { formatDay, formatRupiah } from '@/shared/lib/format';
import type { Category, Claim, ClaimStatus, ReceiptReading } from '../types';

export const statusLabels: Record<ClaimStatus, string> = {
    pending: 'Menunggu',
    approved: 'Disetujui',
    rejected: 'Ditolak',
    cancelled: 'Dibatalkan',
    paid: 'Dibayar',
};

/** The limits of a category in one line, or that it has none. */
export function limitsOf(category: Category): string {
    const parts = [
        category.per_claim !== null ? `${formatRupiah(category.per_claim)} per klaim` : null,
        category.per_month !== null ? `${formatRupiah(category.per_month)} per bulan` : null,
        category.per_year !== null ? `${formatRupiah(category.per_year)} per tahun` : null,
    ].filter((part) => part !== null);

    return parts.length ? parts.join(' · ') : 'Tanpa batas';
}

/** What a claim waits for, once it is approved. */
export function payoutOf(status: ClaimStatus, inPayroll: boolean): string | null {
    if (status === 'paid') return null;
    if (status !== 'approved') return null;

    return inPayroll ? 'Masuk periode payroll, dibayar saat periode diakui.' : 'Menunggu dibayar.';
}

/** What a claim is worth: what was agreed to once an approver has said, and what was asked until then. */
export function worthOf(claim: Pick<Claim, 'amount' | 'approved_amount'>): number {
    return claim.approved_amount ?? claim.amount;
}

/** "Disetujui Rp 300.000 dari Rp 400.000" when an approver agreed to less than was asked, otherwise nothing. */
export function agreedLessOf(claim: Pick<Claim, 'amount' | 'approved_amount' | 'status'>): string | null {
    if (claim.status === 'rejected' || claim.status === 'cancelled') return null;
    if (claim.approved_amount === null || claim.approved_amount >= claim.amount) return null;

    return `${claim.status === 'pending' ? 'Sejauh ini disetujui' : 'Disetujui'} ${formatRupiah(claim.approved_amount)} dari ${formatRupiah(claim.amount)}`;
}

/** Why a receipt gave no proposal, or nothing when it did. The claim goes on in every case. */
export function withoutReading(reading: ReceiptReading): string | null {
    switch (reading.status) {
        case 'read':
            return null;
        case 'disabled':
            return 'Pembaca struk belum diaktifkan perusahaan. Isi formulir sendiri.';
        case 'failed':
            return 'Struk belum bisa dibaca sekarang. Isi formulir sendiri; klaim tetap bisa diajukan.';
        case 'nothing':
            return 'Tidak ada yang bisa dibaca dari struk ini. Isi formulir sendiri.';
    }
}

/** What a reading found, in a line: merchant, date, total and how sure the reader is. */
export function readingOf(reading: ReceiptReading): string {
    const parts = [
        reading.merchant ?? null,
        reading.date ? formatDay(reading.date) : null,
        reading.total ? formatRupiah(reading.total) : null,
        typeof reading.confidence === 'number' ? `keyakinan ${Math.round(reading.confidence * 100)}%` : null,
    ].filter((part) => part !== null);

    return parts.join(' · ');
}

/** The form's fields a reading would fill: only what it found, as the form takes them. */
export function proposalOf(reading: ReceiptReading): { amount?: string; expense_date?: string } {
    return {
        ...(reading.total ? { amount: String(reading.total) } : {}),
        ...(reading.date ? { expense_date: reading.date } : {}),
    };
}

/** Whether a read total is more than 1% from what is claimed, the line an approver is warned at. */
export function gapOver(read: number, claimed: number): boolean {
    return Math.abs(read - claimed) * 100 > claimed;
}
