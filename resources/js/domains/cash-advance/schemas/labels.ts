import { formatRupiah } from '@/shared/lib/format';
import type { AdvanceStatus, Installment, InstallmentStatus, Policy } from '../types';

export const statusLabels: Record<AdvanceStatus, string> = {
    pending: 'Menunggu',
    approved: 'Disetujui',
    rejected: 'Ditolak',
    cancelled: 'Dibatalkan',
    active: 'Dicicil',
    settled: 'Lunas',
};

export const installmentLabels: Record<InstallmentStatus, string> = {
    scheduled: 'Terjadwal',
    deducted: 'Dipotong',
    failed: 'Gagal dipotong',
    waived: 'Dibebaskan',
    settled: 'Lunas',
};

const months = [
    'Januari',
    'Februari',
    'Maret',
    'April',
    'Mei',
    'Juni',
    'Juli',
    'Agustus',
    'September',
    'Oktober',
    'November',
    'Desember',
];

/** `2027-01` as "Januari 2027"; anything else as it came. */
export function monthOf(period: string): string {
    const [year, month] = period.split('-');
    const name = months[Number(month) - 1];

    return name && year ? `${name} ${year}` : period;
}

/** `1200` as "12%", `1250` as "12,5%": a yearly rate as a person says it. */
export function percentOf(bps: number): string {
    const whole = Math.floor(bps / 100);
    const part = bps % 100;
    if (part === 0) return `${whole}%`;

    return `${whole},${part % 10 === 0 ? part / 10 : String(part).padStart(2, '0')}%`;
}

/** What a person typed as a yearly rate ("12", "12,5", "12.05") in basis points; text that is no number as it came. */
export function bpsOfPercent(typed: string): string {
    const text = typed.trim().replace(',', '.');
    if (text === '') return '';
    if (!/^\d+(\.\d{1,2})?$/.test(text)) return typed;

    return String(Math.round(Number(text) * 100));
}

/** Basis points as the text of a percentage field: `1250` as "12,5". */
export function percentText(bps: number): string {
    return percentOf(bps).replace('%', '');
}

/**
 * Flat interest over the whole tenor: principal x yearly rate x months / 12, to the nearest rupiah
 * (a half rounds up). The same arithmetic as the server's, in whole numbers so that it cannot drift.
 */
export function interestTotal(principal: number, bps: number, tenor: number): number {
    const divisor = 120000n;
    const scaled = BigInt(Math.trunc(principal)) * BigInt(Math.trunc(bps)) * BigInt(Math.trunc(tenor));

    return Number((scaled * 2n + divisor) / (divisor * 2n));
}

/** The terms in one sentence, for whoever is about to ask. */
export function termsOf(policy: Policy): string {
    const interest =
        policy.interest_bps_per_year > 0
            ? ` Bunga ${percentOf(policy.interest_bps_per_year)} per tahun, flat, dikunci saat dicairkan.`
            : ' Tanpa bunga.';

    return `Paling banyak ${policy.ceiling_months} kali gaji pokok dan tunjangan tetap (dihitung bersama kasbon yang belum lunas), dicicil sampai ${policy.max_tenor} bulan, minimal ${policy.min_service_months} bulan bekerja. Potongan paling banyak ${policy.deduction_percent}% dari gaji periode.${interest}`;
}

/** What a request would cost at today's rate, for whoever is about to ask; null while a figure is missing. */
export function estimateOf(
    principal: string,
    tenor: string,
    bps: number,
): { interest: number; each: number; total: number } | null {
    const sum = Number(principal);
    const months = Number(tenor);
    if (!Number.isInteger(sum) || !Number.isInteger(months) || sum < 1 || months < 1 || bps <= 0) return null;
    const interest = interestTotal(sum, bps, months);

    return { interest, each: Math.floor((sum + interest) / months), total: sum + interest };
}

/** One installment as it reads: its sum, and how it splits when there is interest. */
export function splitOf(row: Pick<Installment, 'amount' | 'principal' | 'interest'>): string {
    return row.interest > 0
        ? `${formatRupiah(row.amount)} (pokok ${formatRupiah(row.principal)} + bunga ${formatRupiah(row.interest)})`
        : formatRupiah(row.amount);
}

/** What an advance waits for, or the next installment it takes. */
export function nextOf(
    status: AdvanceStatus,
    installments: { period: string; amount: number; status: InstallmentStatus }[],
): string | null {
    if (status === 'approved') return 'Menunggu dicairkan oleh Finance.';
    if (status !== 'active') return null;
    const next = installments.find((one) => one.status === 'scheduled' || one.status === 'failed');

    return next ? `Cicilan berikutnya: ${monthOf(next.period)}.` : null;
}
