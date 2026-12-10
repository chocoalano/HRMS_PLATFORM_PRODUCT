export { cn } from 'cn';

const dates = new Intl.DateTimeFormat('id-ID', { dateStyle: 'long', timeZone: 'UTC' });

/** A `YYYY-MM-DD` date as Indonesians read it, such as "17 Agustus 1990". Read as UTC so no time zone shifts the day. */
export function formatDate(date: string): string {
    const parsed = new Date(`${date}T00:00:00Z`);

    return Number.isNaN(parsed.getTime()) ? date : dates.format(parsed);
}
