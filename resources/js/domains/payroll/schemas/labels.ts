import { formatNumber, zonedParts } from '@/shared/lib/format';

import type { Component, CutoffState, DeliveryState, PeriodException } from '../types';

export const rupiah = (amount: number) =>
    formatNumber(amount, {
        style: 'currency',
        currency: 'IDR',
        maximumFractionDigits: 0,
    });

const months = new Intl.DateTimeFormat('id-ID', {
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
});

/** A `YYYY-MM` month, such as "Desember 2026". */
export const spokenMonth = (month: string) => months.format(new Date(`${month}-01T00:00:00Z`));

/** The year behind, the month ahead, and the one on the screen. */
export function monthChoices(selected: string, today = new Date()) {
    const found = new Set([selected]);
    const now = zonedParts(today);
    for (let offset = -12; offset <= 1; offset++) {
        const month = new Date(Date.UTC(now.year, now.month - 1 + offset, 1));
        found.add(month.toISOString().slice(0, 7));
    }

    return [...found]
        .sort()
        .reverse()
        .map((value) => ({ value, label: spokenMonth(value) }));
}

/** An amount as typed, such as "Rp 7.500.000". What is not a whole number is sent as is, to be refused. */
export function typedAmount(text: string): number | string | null {
    const digits = text.replace(/rp|[.\s]/gi, '');
    if (digits === '') {
        return null;
    }

    return /^\d+$/.test(digits) ? Number(digits) : text;
}

export const stateLabels: Record<CutoffState, string> = {
    open: 'Belum disusun',
    preview: 'Pratinjau',
    locked: 'Terkunci',
    exported: 'Diserahkan ke Finance',
    acknowledged: 'Diakui Finance',
};

export const componentLabels: Record<Component, string> = {
    base_pay: 'Upah pokok',
    unpaid_leave: 'Potongan cuti tanpa upah',
    overtime: 'Lembur',
    reimbursement: 'Reimbursement',
    cash_advance: 'Cicilan kasbon',
    ewa: 'Pengembalian penarikan upah lebih awal',
    bpjs: 'Iuran BPJS karyawan',
    pph21: 'PPh 21',
    thr: 'THR',
    employer_contribution: 'Iuran BPJS pemberi kerja (info)',
    tax_borne: 'PPh 21 ditanggung perusahaan',
    tax_allowance: 'Tunjangan PPh 21 (gross-up)',
    pph21_surcharge: 'Tambahan 20% PPh 21 tanpa NPWP/NIK',
    pph26: 'PPh Pasal 26 final',
    loan_benefit: 'Manfaat pinjaman bunga rendah (info, kena pajak)',
};

/** Said wherever the figures are shown, so that they are not taken for more than they are. */
export const taxDisclaimer =
    'Dihitung dari tarif yang tersimpan di aplikasi ini, bukan pengganti konsultan pajak, dan bukan dokumen DJP.';

export const exceptionLabels: Record<PeriodException['kind'], string> = {
    deduction_failed: 'Cicilan kasbon tidak terpotong utuh',
    ewa_deduction_failed: 'Penarikan upah lebih awal tidak terpotong utuh',
    export_mismatch: 'Total pengakuan Finance berbeda',
    delivery_failed: 'Kiriman ke sistem akuntansi gagal',
};

/**
 * What the server refused when a period's exception is settled. It answers on the reason for a
 * waiver without one and on the period when it is not locked yet; the dialog has one field and one banner.
 */
export function exceptionRefusal(errors: Partial<Record<string, string>>) {
    return { reason: errors.note ?? errors.reason, period: errors.period };
}

/** Taken by the receiver is not acknowledged by Finance: the two are said apart. */
export const deliveryStateLabels: Record<DeliveryState['status'], string> = {
    pending: 'Menunggu dikirim',
    accepted: 'Diterima penerima',
    failed: 'Gagal terkirim',
    cancelled: 'Dibatalkan',
    discarded: 'Dibuang',
};

/** What the person at the page may do next with a period in this state. */
export function nextStep(state: CutoffState): string {
    switch (state) {
        case 'open':
            return 'Susun pratinjau untuk melihat angka periode ini.';
        case 'preview':
            return 'Periksa pratinjau, lalu minta orang lain yang berwenang mengunci periode.';
        case 'locked':
            return 'Serahkan ke Finance agar berkasnya bisa diunduh.';
        case 'exported':
            return 'Menunggu Finance mengakui total yang diterima.';
        case 'acknowledged':
            return 'Selesai. Klaim dan cicilan periode ini sudah ditandai dibayar.';
    }
}

/** Why the lock button is still shut, or null when it may be pressed. */
export function lockBlock(blockers: string[], preparedByMe: boolean): string | null {
    if (blockers.length) {
        return `Masih ada ${blockers.length} hal yang harus diselesaikan.`;
    }
    if (preparedByMe) {
        return 'Periode ini disusun oleh Anda; orang lain yang mengunci.';
    }

    return null;
}
