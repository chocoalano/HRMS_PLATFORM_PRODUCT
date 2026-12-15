import { formatNumber } from '@/shared/lib/format';

export const rupiah = (amount: number) =>
    formatNumber(amount, { style: 'currency', currency: 'IDR', maximumFractionDigits: 0 });

const months = new Intl.DateTimeFormat('id-ID', { month: 'long', year: 'numeric', timeZone: 'UTC' });

/** A `YYYY-MM` month, such as "Desember 2026". */
export const spokenMonth = (month: string) => months.format(new Date(`${month}-01T00:00:00Z`));

/** The year behind, the month ahead, and the one on the screen. */
export function monthChoices(selected: string, today = new Date()) {
    const found = new Set([selected]);
    for (let offset = -12; offset <= 1; offset++) {
        const month = new Date(Date.UTC(today.getFullYear(), today.getMonth() + offset, 1));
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
