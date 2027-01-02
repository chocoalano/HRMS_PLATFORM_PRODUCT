import { formatNumber, formatRupiah } from '@/shared/lib/format';
import type { FeeBearer, FeeKind, Policy, Provider, Repayment, Sandbox, Withdrawal, WithdrawalStatus } from '../types';

/** What HRMS is and is not here. Said on every page of the feature. */
export const NOT_A_PROVIDER =
    '{app} bukan penyedia penarikan upah lebih awal dan tidak memegang dana. Pencairan dilakukan penyedia milik perusahaan; {app} menghitung batas, mencatat, dan memotongnya dari gaji.';

export const statusLabels: Record<WithdrawalStatus, string> = {
    requested: 'Dikirim ke penyedia',
    paid: 'Dibayarkan',
    failed: 'Tidak dibayarkan',
    unknown: 'Hasil belum diketahui',
};

export const statusTones: Record<WithdrawalStatus, 'default' | 'secondary' | 'destructive' | 'outline'> = {
    requested: 'secondary',
    paid: 'default',
    failed: 'destructive',
    unknown: 'outline',
};

export const repaymentLabels: Record<Repayment, string> = {
    open: 'Akan dipotong dari gaji',
    carried: 'Masuk periode payroll',
    deducted: 'Sudah dipotong',
    failed: 'Gagal dipotong',
    waived: 'Dibebaskan',
};

export const feeKindLabels: Record<FeeKind, string> = {
    none: 'Tanpa biaya',
    fixed: 'Tetap (rupiah)',
    percent: 'Persen (basis poin)',
};

export const feeBearerLabels: Record<FeeBearer, string> = {
    employee: 'Karyawan',
    company: 'Perusahaan',
};

export const providerLabels: Record<Provider, string> = {
    sandbox: 'Uji coba (tidak mengirim apa pun)',
    http_v1: 'Penyedia sendiri (http_v1)',
};

export const sandboxLabels: Record<Sandbox, string> = {
    paid: 'Dibayarkan',
    failed: 'Ditolak',
    unknown: 'Hasil tidak diketahui',
};

/** A new key for one form, so that the same form sent twice is one withdrawal. */
export function newKey(random: () => string = () => crypto.randomUUID()): string {
    return random();
}

/** What the provider charges for `amount`, as the server works it out (percent in basis points, rounded half up). */
export function feeOf(policy: Pick<Policy, 'fee_kind' | 'fee_value'>, amount: number): number {
    if (policy.fee_kind === 'none') return 0;
    if (policy.fee_kind === 'fixed') return policy.fee_value;

    return Number((BigInt(amount) * BigInt(policy.fee_value) * 2n + 10_000n) / 20_000n);
}

/** What pay takes back: the sum, and the fee when the employee bears it. */
export function owedOf(policy: Pick<Policy, 'fee_kind' | 'fee_value' | 'fee_bearer'>, amount: number): number {
    return policy.fee_bearer === 'employee' ? amount + feeOf(policy, amount) : amount;
}

/** The fee in a line, for the terms. */
export function feeText(policy: Pick<Policy, 'fee_kind' | 'fee_value' | 'fee_bearer'>): string {
    if (policy.fee_kind === 'none' || policy.fee_value === 0) return 'Tanpa biaya.';
    const sum =
        policy.fee_kind === 'fixed'
            ? formatRupiah(policy.fee_value)
            : `${formatNumber(policy.fee_value / 100, { maximumFractionDigits: 2 })}% dari jumlah`;

    return `Biaya ${sum}, ditanggung ${feeBearerLabels[policy.fee_bearer].toLowerCase()}.`;
}

/** The terms in the order a person weighs them. */
export function termsOf(policy: Policy): string[] {
    return [
        `Paling banyak ${policy.percent_cap}% dari upah yang sudah Anda hasilkan di periode berjalan, dikurangi penarikan yang belum dipotong, cicilan kasbon, serta perkiraan BPJS dan PPh 21.`,
        `Setiap penarikan antara ${formatRupiah(policy.min_amount)} dan ${formatRupiah(policy.max_amount)}, paling banyak ${policy.max_per_period} kali per periode.`,
        policy.min_service_months > 0
            ? `Masa kerja paling sedikit ${policy.min_service_months} bulan.`
            : 'Tanpa syarat masa kerja.',
        feeText(policy),
        'Yang ditarik dipotong dari gaji periode itu lewat payroll. Penarikan tidak menambah penghasilan Anda.',
    ];
}

/** What becomes of a withdrawal at payroll: nothing when it was not paid out, and not yet when nobody knows if it was. */
export function repaymentOf(withdrawal: Pick<Withdrawal, 'status' | 'repayment'>): string {
    if (withdrawal.status === 'failed') return 'Tidak dipotong';
    if (withdrawal.status === 'unknown' || withdrawal.status === 'requested')
        return 'Dipotong bila terbukti dibayarkan';

    return repaymentLabels[withdrawal.repayment];
}

/** What pay takes back for a withdrawal: nothing when it was not paid out. */
export function deductionOf(withdrawal: Pick<Withdrawal, 'status' | 'owed'>): string {
    return withdrawal.status === 'failed' ? 'Tidak dipotong' : formatRupiah(withdrawal.owed);
}

/** Why a withdrawal waits for a person at finance, in a line. */
export function attentionOf(status: WithdrawalStatus): string {
    return status === 'failed'
        ? 'Tidak dibayarkan (ditolak atau tidak pernah diterima penyedia). Tidak dipotong dari gaji; tutup dengan catatan.'
        : 'Hasilnya belum diketahui. Periksa ke penyedia sebelum menutupnya.';
}
