import { formatDate } from '@/shared/lib/format';

import type { Portion } from '../types';

export const employmentLabels: Record<string, string> = {
    permanent: 'Tetap (PKWTT)',
    contract: 'Kontrak (PKWT)',
    probation: 'Percobaan',
    intern: 'Magang',
    freelance: 'Lepas',
};

export function spokenRange(from: string, to: string): string {
    return from === to ? formatDate(from) : `${formatDate(from)} – ${formatDate(to)}`;
}

export const lengthOptions: { value: '' | Portion; label: string }[] = [
    { value: '', label: 'Sehari penuh' },
    { value: 'first_half', label: 'Setengah hari, paruh pertama' },
    { value: 'second_half', label: 'Setengah hari, paruh kedua' },
];

/** Days as people write them: 12, 1,5. */
export function dayCount(days: number): string {
    return days.toLocaleString('id-ID');
}

export function spokenWhen(one: { starts_on: string; ends_on: string; portion: Portion | null }): string {
    const range = spokenRange(one.starts_on, one.ends_on);

    return one.portion ? `${range}, paruh ${one.portion === 'first_half' ? 'pertama' : 'kedua'}` : range;
}

export const accrualOptions = [
    { value: 'manual', label: 'Manual, HR yang memberi' },
    { value: 'yearly', label: 'Otomatis tiap awal tahun' },
    { value: 'monthly', label: 'Otomatis tiap bulan (seperdua belas)' },
];

export const monthNames = [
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
];

export const expiryOptions = [
    { value: '', label: 'Tidak hangus' },
    ...monthNames.map((name, index) => ({ value: String(index + 1), label: `Setelah akhir ${name}` })),
];
