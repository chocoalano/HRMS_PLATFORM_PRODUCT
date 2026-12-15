/** Numbers and dates as Indonesians write them. */
const dates = new Intl.DateTimeFormat('id-ID', { dateStyle: 'long', timeZone: 'UTC' });
const moments = new Intl.DateTimeFormat('id-ID', { dateStyle: 'medium', timeStyle: 'short' });

export function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
    return new Intl.NumberFormat('id-ID', options).format(value);
}

/** A `YYYY-MM-DD` date, such as "17 Agustus 1990". Read as UTC so no time zone shifts the day. */
export function formatDate(date: string): string {
    const parsed = new Date(`${date}T00:00:00Z`);

    return Number.isNaN(parsed.getTime()) ? date : dates.format(parsed);
}

/** An instant as the reader's own clock has it. */
export function formatDateTime(instant: string): string {
    const parsed = new Date(instant);

    return Number.isNaN(parsed.getTime()) ? instant : moments.format(parsed);
}

/** A `YYYY-MM-DD` date moved by whole days. */
export function addDays(date: string, days: number): string {
    const moved = new Date(`${date}T00:00:00Z`);
    moved.setUTCDate(moved.getUTCDate() + days);

    return moved.toISOString().slice(0, 10);
}

const shortDays = new Intl.DateTimeFormat('id-ID', {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
    timeZone: 'UTC',
});

/** A date as a column heading, such as "Sen, 14 Des". */
export function formatDay(date: string): string {
    const parsed = new Date(`${date}T00:00:00Z`);

    return Number.isNaN(parsed.getTime()) ? date : shortDays.format(parsed);
}

const monthNames = new Intl.DateTimeFormat('id-ID', { month: 'long', year: 'numeric', timeZone: 'UTC' });

/** A `YYYY-MM` month, such as "Desember 2026". */
export function formatMonth(month: string): string {
    const parsed = new Date(`${month}-01T00:00:00Z`);

    return Number.isNaN(parsed.getTime()) ? month : monthNames.format(parsed);
}

/** The last twelve months to choose from, and the one on screen if it is older. */
export function monthChoices(selected: string): { value: string; label: string }[] {
    const now = new Date();
    const months = Array.from({ length: 12 }, (_, back) =>
        new Date(Date.UTC(now.getFullYear(), now.getMonth() - back, 1)).toISOString().slice(0, 7),
    );

    return (months.includes(selected) ? months : [...months, selected]).map((value) => ({
        value,
        label: formatMonth(value),
    }));
}
